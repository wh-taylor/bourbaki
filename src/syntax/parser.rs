use std::collections::{HashMap, HashSet};

use crate::syntax::{
    ast::{
        Associativity, AstFile, Binding, Declaration, Expression, Fixity, LetBinding, Node, NodeId,
        Parameter, Proposition, SourceSpan, Statement, Term, TheoremKind,
    },
    token::{FileID, Token, TokenKind, TokenPosition},
};

const DEFAULT_PRECEDENCE: u16 = 50;
const JUXTAPOSITION_PRECEDENCE: u16 = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub position: TokenPosition,
    pub kind: ParseErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseErrorKind {
    UnexpectedToken {
        expected: &'static str,
        found: TokenKind,
    },
    InvalidPrecedence(String),
    DuplicateFixity(String),
    MissingFixity(String),
    InvalidOperatorUse(String),
    LocalConstructOutsideBlock,
}

#[derive(Debug, Clone)]
pub struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
    scopes: Vec<HashMap<String, Fixity>>,
    operator_stops: Vec<String>,
    lbrace_juxtaposition_stops: usize,
    next_node_id: u32,
}

impl Parser {
    pub fn new(mut tokens: Vec<Token>) -> Self {
        if tokens.is_empty()
            || !matches!(
                tokens.last().map(|token| &token.content),
                Some(TokenKind::Eof)
            )
        {
            let position = tokens
                .last()
                .map(|token| TokenPosition {
                    file_id: token.position.file_id,
                    index: token.position.index.saturating_add(token.position.length),
                    column: token.position.column.saturating_add(token.position.length),
                    line: token.position.line,
                    length: 0,
                })
                .unwrap_or(TokenPosition {
                    file_id: FileID(0),
                    index: 0,
                    column: 1,
                    line: 1,
                    length: 0,
                });
            tokens.push(Token {
                content: TokenKind::Eof,
                position,
            });
        }

        Self {
            tokens,
            cursor: 0,
            scopes: vec![HashMap::new()],
            operator_stops: Vec::new(),
            lbrace_juxtaposition_stops: 0,
            next_node_id: 0,
        }
    }

    pub fn parse_file_complete(&mut self) -> Result<Node<AstFile>, ParseError> {
        let start = self.current().position.clone();
        let mut declarations = Vec::new();
        while !matches!(self.current().content, TokenKind::Eof) {
            declarations.push(self.parse_declaration()?);
        }
        let end = self.current().position.clone();
        Ok(self.node(span_between(&start, &end), AstFile { declarations }))
    }

    fn parse_declaration(&mut self) -> Result<Node<Declaration>, ParseError> {
        match self.current().content {
            TokenKind::Use => self.parse_use_declaration(),
            TokenKind::Define => self.parse_define_declaration(),
            TokenKind::Axiom => self.parse_axiom_declaration(),
            TokenKind::Theorem => self.parse_theorem_declaration(TheoremKind::Theorem),
            TokenKind::Lemma => self.parse_theorem_declaration(TheoremKind::Lemma),
            TokenKind::Corollary => self.parse_theorem_declaration(TheoremKind::Corollary),
            _ => Err(self.unexpected("a top-level declaration")),
        }
    }

    fn parse_use_declaration(&mut self) -> Result<Node<Declaration>, ParseError> {
        let start = self.expect_kind(TokenKind::Use, "use")?;
        let path = self.parse_dotted_name()?;
        let alias = if matches!(self.current().content, TokenKind::As) {
            self.advance();
            Some(self.expect_identifier()?.0)
        } else {
            None
        };
        let end = self.expect_kind(TokenKind::Semi, ";")?;
        Ok(self.node(
            span_between(&start.position, &end.position),
            Declaration::Use { path, alias },
        ))
    }

    fn parse_define_declaration(&mut self) -> Result<Node<Declaration>, ParseError> {
        let start = self.expect_kind(TokenKind::Define, "define")?;
        let (name, _) = self.expect_identifier()?;
        let parameters = self.parse_parameters()?;
        let type_annotation = if matches!(self.current().content, TokenKind::Colon) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        let fixities =
            self.fixities_from_parameters_and_type(&parameters, type_annotation.as_ref())?;

        if matches!(self.current().content, TokenKind::ColonEq) {
            if type_annotation.is_some() {
                return Err(self.unexpected("':=' or a definition body, not both"));
            }
            self.push_scope();
            let value_result = (|| {
                self.install_fixities(fixities)?;
                self.advance();
                let value = self.parse_expression()?;
                let end = self.expect_kind(TokenKind::Semi, ";")?;
                Ok((value, end))
            })();
            self.pop_scope();
            let (value, end) = value_result?;
            return Ok(self.node(
                span_between(&start.position, &end.position),
                Declaration::Define {
                    name,
                    parameters,
                    type_annotation: None,
                    body: None,
                    value: Some(value),
                },
            ));
        }

        self.push_scope();
        let body_result = (|| {
            self.install_fixities(fixities)?;
            self.parse_statements_braced()
        })();
        self.pop_scope();
        let (body, end) = body_result?;

        Ok(self.node(
            span_between(&start.position, &end.position),
            Declaration::Define {
                name,
                parameters,
                type_annotation,
                body: Some(body),
                value: None,
            },
        ))
    }

    fn parse_axiom_declaration(&mut self) -> Result<Node<Declaration>, ParseError> {
        let start = self.expect_kind(TokenKind::Axiom, "axiom")?;
        match self.current().content {
            TokenKind::Define => {
                self.advance();
                let (name, _) = self.expect_identifier()?;
                let parameters = self.parse_parameters()?;
                self.expect_kind(TokenKind::Colon, ":")?;
                let type_annotation = self.parse_type()?;
                let end = self.expect_kind(TokenKind::Semi, ";")?;
                Ok(self.node(
                    span_between(&start.position, &end.position),
                    Declaration::AxiomDefine {
                        name,
                        parameters,
                        type_annotation,
                    },
                ))
            }
            TokenKind::Theorem => {
                self.advance();
                let (name, _) = self.expect_identifier()?;
                self.push_scope();
                let signature_result = self.parse_statements_braced();
                self.pop_scope();
                let (signature, end) = signature_result?;
                Ok(self.node(
                    span_between(&start.position, &end.position),
                    Declaration::AxiomTheorem { name, signature },
                ))
            }
            _ => Err(self.unexpected("'define' or 'theorem' after 'axiom'")),
        }
    }

    fn parse_theorem_declaration(
        &mut self,
        kind: TheoremKind,
    ) -> Result<Node<Declaration>, ParseError> {
        let start = self.advance();
        let (name, _) = self.expect_identifier()?;
        self.push_scope();
        let declaration_result = (|| {
            let (signature, _) = self.parse_statements_braced()?;
            self.expect_kind(TokenKind::Proof, "proof")?;
            let (proof, end) = self.parse_scoped_statements_braced()?;
            Ok((signature, proof, end))
        })();
        self.pop_scope();
        let (signature, proof, end) = declaration_result?;
        Ok(self.node(
            span_between(&start.position, &end.position),
            Declaration::Theorem {
                kind,
                name,
                signature,
                proof: Some(proof),
            },
        ))
    }

    fn parse_parameters(&mut self) -> Result<Vec<Parameter>, ParseError> {
        if !matches!(self.current().content, TokenKind::LBracket) {
            return Ok(Vec::new());
        }
        self.advance();
        let mut parameters = vec![self.parse_parameter()?];
        while matches!(self.current().content, TokenKind::Comma) {
            self.advance();
            parameters.push(self.parse_parameter()?);
        }
        self.expect_kind(TokenKind::RBracket, "]")?;
        Ok(parameters)
    }

    fn parse_parameter(&mut self) -> Result<Parameter, ParseError> {
        let (name, _) = self.expect_identifier()?;
        let type_annotation = if matches!(self.current().content, TokenKind::Colon) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        Ok(Parameter {
            name,
            type_annotation,
        })
    }

    pub fn parse_type_complete(&mut self) -> Result<Node<Term>, ParseError> {
        let value = self.parse_type()?;
        if !matches!(self.current().content, TokenKind::Eof) {
            return Err(self.unexpected("end of input"));
        }
        Ok(value)
    }

    fn parse_type(&mut self) -> Result<Node<Term>, ParseError> {
        self.lbrace_juxtaposition_stops += 1;
        let left_result = if self.looks_like_type_application() {
            self.parse_type_application()
        } else {
            self.parse_term()
        };
        self.lbrace_juxtaposition_stops -= 1;
        let left = left_result?;
        if !matches!(self.current().content, TokenKind::Arrow) {
            return Ok(left);
        }

        self.advance();
        let right = self.parse_type()?;
        let span = span_between_spans(&left.span, &right.span);
        match left.kind {
            Term::Tuple(domains) => Ok(self.node(
                span,
                Term::TupleArrow {
                    domains,
                    codomain: Box::new(right),
                },
            )),
            _ => Ok(self.node(
                span,
                Term::Arrow {
                    domain: Box::new(left),
                    codomain: Box::new(right),
                },
            )),
        }
    }

    fn parse_expression(&mut self) -> Result<Expression, ParseError> {
        let proposition = self.parse_proposition_bp(0)?;
        match proposition.kind {
            Proposition::Term(term) => Ok(Expression::Term(term)),
            _ => Ok(Expression::Proposition(proposition)),
        }
    }

    fn parse_statements_braced(&mut self) -> Result<(Vec<Node<Statement>>, Token), ParseError> {
        self.expect_kind(TokenKind::LBrace, "{")?;
        let mut statements = Vec::new();
        while !matches!(self.current().content, TokenKind::RBrace | TokenKind::Eof) {
            statements.push(self.parse_statement()?);
        }
        let end = self.expect_kind(TokenKind::RBrace, "}")?;
        Ok((statements, end))
    }

    fn parse_scoped_statements_braced(
        &mut self,
    ) -> Result<(Vec<Node<Statement>>, Token), ParseError> {
        self.push_scope();
        let result = self.parse_statements_braced();
        self.pop_scope();
        result
    }

    fn parse_statement(&mut self) -> Result<Node<Statement>, ParseError> {
        match self.current().content {
            TokenKind::Suppose => self.parse_suppose_statement(),
            TokenKind::Let => self.parse_let_statement(),
            TokenKind::The => self.parse_the_statement(),
            TokenKind::Sorry => {
                let token = self.advance();
                let end = self.expect_kind(TokenKind::Semi, ";")?;
                Ok(self.node(
                    span_between(&token.position, &end.position),
                    Statement::Sorry,
                ))
            }
            TokenKind::Then => self.parse_then_statement(),
            _ => Err(self.unexpected("a statement")),
        }
    }

    fn parse_suppose_statement(&mut self) -> Result<Node<Statement>, ParseError> {
        let start = self.advance();
        if self.looks_like_binding_group() {
            let mut bindings = vec![self.parse_binding_group()?];
            while self.comma_starts_binding_group() {
                self.advance();
                bindings.push(self.parse_binding_group()?);
            }
            let end = self.expect_kind(TokenKind::Semi, ";")?;
            for binding in &bindings {
                if let Some(type_annotation) = &binding.type_annotation {
                    self.install_type_fixities(type_annotation)?;
                }
            }
            return Ok(self.node(
                span_between(&start.position, &end.position),
                Statement::SupposeBindings(bindings),
            ));
        }

        let proposition = self.parse_proposition_bp(0)?;
        let label = if matches!(self.current().content, TokenKind::As) {
            self.advance();
            Some(self.expect_identifier()?.0)
        } else {
            None
        };
        if matches!(self.current().content, TokenKind::LBrace) {
            let (body, end) = self.parse_scoped_statements_braced()?;
            Ok(self.node(
                span_between(&start.position, &end.position),
                Statement::SupposeBlock { proposition, body },
            ))
        } else {
            let end = self.expect_kind(TokenKind::Semi, ";")?;
            Ok(self.node(
                span_between(&start.position, &end.position),
                Statement::Suppose { proposition, label },
            ))
        }
    }

    fn parse_let_statement(&mut self) -> Result<Node<Statement>, ParseError> {
        if self.starts_fixity_keyword_at(1) {
            let binding = self.parse_local_fixity_statement()?;
            return Ok(self.node(binding.span, Statement::Let(vec![binding.kind])));
        }
        let start = self.expect_kind(TokenKind::Let, "let")?.position;

        let mut names = vec![self.expect_identifier()?.0];
        while matches!(self.current().content, TokenKind::Comma) {
            self.advance();
            names.push(self.expect_identifier()?.0);
        }

        if matches!(self.current().content, TokenKind::Eq)
            && matches!(self.kind_at(1), Some(TokenKind::The))
        {
            if names.len() != 1 {
                return Err(self.unexpected("a single name before '= the'"));
            }
            self.advance();
            self.advance();
            let description = self.parse_binding_group()?;
            let proposition = self.parse_description_proposition()?;
            self.expect_kind(TokenKind::By, "by")?;
            let evidence = self.parse_source_name()?;
            let end = self.expect_kind(TokenKind::Semi, ";")?;
            let binding = LetBinding::Definite {
                name: names.remove(0),
                description: Binding {
                    proposition: Some(proposition),
                    ..description
                },
                evidence,
            };
            return Ok(self.node(
                span_between(&start, &end.position),
                Statement::Let(vec![binding]),
            ));
        }

        let type_annotation = if matches!(self.current().content, TokenKind::Colon) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        let value = if matches!(self.current().content, TokenKind::Eq) {
            self.advance();
            Some(self.parse_term()?)
        } else {
            None
        };
        let proposition = if matches!(self.current().content, TokenKind::With) {
            self.advance();
            Some(self.parse_proposition_bp(0)?)
        } else {
            None
        };
        let end = self.expect_kind(TokenKind::Semi, ";")?;
        if let Some(annotation) = &type_annotation {
            self.install_type_fixities(annotation)?;
        }
        let bindings = names
            .into_iter()
            .map(|name| LetBinding::Value {
                name,
                type_annotation: type_annotation.clone(),
                value: value.clone(),
                proposition: proposition.clone(),
            })
            .collect();
        Ok(self.node(
            span_between(&start, &end.position),
            Statement::Let(bindings),
        ))
    }

    fn parse_the_statement(&mut self) -> Result<Node<Statement>, ParseError> {
        let start = self.advance();
        let binding = self.parse_binding_group()?;
        let proposition = self.parse_description_proposition()?;
        self.expect_kind(TokenKind::By, "by")?;
        let evidence = self.parse_source_name()?;
        let end = self.expect_kind(TokenKind::Semi, ";")?;
        Ok(self.node(
            span_between(&start.position, &end.position),
            Statement::The {
                binding: Binding {
                    proposition: Some(proposition),
                    ..binding
                },
                evidence,
            },
        ))
    }

    fn parse_then_statement(&mut self) -> Result<Node<Statement>, ParseError> {
        let start = self.advance();
        let proposition = self.parse_proposition_bp(0)?;
        let mut label = None;
        let mut source = None;
        loop {
            match self.current().content {
                TokenKind::As if label.is_none() => {
                    self.advance();
                    label = Some(self.expect_identifier()?.0);
                }
                TokenKind::By if source.is_none() => {
                    self.advance();
                    source = Some(self.parse_source_name()?);
                }
                _ => break,
            }
        }
        let end = self.expect_kind(TokenKind::Semi, ";")?;
        Ok(self.node(
            span_between(&start.position, &end.position),
            Statement::Then {
                proposition,
                label,
                source,
            },
        ))
    }

    fn parse_binding_group(&mut self) -> Result<Binding, ParseError> {
        let mut names = vec![self.expect_identifier()?.0];
        while matches!(self.current().content, TokenKind::Comma)
            && matches!(self.kind_at(1), Some(TokenKind::Identifier(_)))
        {
            self.advance();
            names.push(self.expect_identifier()?.0);
        }
        self.expect_kind(TokenKind::Colon, ":")?;
        let type_annotation = Some(self.parse_type()?);
        let proposition = if matches!(self.current().content, TokenKind::With) {
            self.advance();
            Some(self.parse_proposition_bp(0)?)
        } else {
            None
        };
        Ok(Binding {
            names,
            type_annotation,
            proposition,
        })
    }

    fn looks_like_binding_group(&self) -> bool {
        let mut offset = 0;
        if !matches!(self.kind_at(offset), Some(TokenKind::Identifier(_))) {
            return false;
        }
        offset += 1;
        while self.kind_at(offset) == Some(&TokenKind::Comma)
            && matches!(self.kind_at(offset + 1), Some(TokenKind::Identifier(_)))
        {
            offset += 2;
        }
        self.kind_at(offset) == Some(&TokenKind::Colon)
    }

    fn comma_starts_binding_group(&self) -> bool {
        if self.kind_at(0) != Some(&TokenKind::Comma)
            || !matches!(self.kind_at(1), Some(TokenKind::Identifier(_)))
        {
            return false;
        }
        let mut offset = 2;
        while self.kind_at(offset) == Some(&TokenKind::Comma)
            && matches!(self.kind_at(offset + 1), Some(TokenKind::Identifier(_)))
        {
            offset += 2;
        }
        self.kind_at(offset) == Some(&TokenKind::Colon)
    }

    fn parse_dotted_name(&mut self) -> Result<Vec<String>, ParseError> {
        let (first, _) = self.expect_identifier()?;
        let mut parts = vec![first];
        while matches!(self.current().content, TokenKind::Dot) {
            self.advance();
            parts.push(self.expect_identifier()?.0);
        }
        Ok(parts)
    }

    fn parse_source_name(&mut self) -> Result<String, ParseError> {
        Ok(self.parse_dotted_name()?.join("."))
    }

    fn expect_identifier(&mut self) -> Result<(String, Token), ParseError> {
        let token = self.advance();
        match token.content.clone() {
            TokenKind::Identifier(name) => Ok((name, token)),
            other => Err(ParseError {
                position: token.position,
                kind: ParseErrorKind::UnexpectedToken {
                    expected: "an identifier",
                    found: other,
                },
            }),
        }
    }

    fn fixities_from_parameters_and_type(
        &self,
        parameters: &[Parameter],
        type_annotation: Option<&Node<Term>>,
    ) -> Result<Vec<(String, Fixity, SourceSpan)>, ParseError> {
        let mut fixities = Vec::new();
        for parameter in parameters {
            if let Some(annotation) = &parameter.type_annotation {
                self.collect_type_fixities(annotation, &mut fixities);
            }
        }
        if let Some(annotation) = type_annotation {
            self.collect_type_fixities(annotation, &mut fixities);
        }
        self.check_fixity_set(&fixities)?;
        Ok(fixities)
    }

    fn fixities_from_bindings(
        &self,
        bindings: &[Binding],
    ) -> Result<Vec<(String, Fixity, SourceSpan)>, ParseError> {
        let mut fixities = Vec::new();
        for binding in bindings {
            if let Some(annotation) = &binding.type_annotation {
                self.collect_type_fixities(annotation, &mut fixities);
            }
        }
        self.check_fixity_set(&fixities)?;
        Ok(fixities)
    }

    fn install_type_fixities(&mut self, annotation: &Node<Term>) -> Result<(), ParseError> {
        let mut fixities = Vec::new();
        self.collect_type_fixities(annotation, &mut fixities);
        self.install_fixities(fixities)
    }

    fn collect_type_fixities(
        &self,
        term: &Node<Term>,
        fixities: &mut Vec<(String, Fixity, SourceSpan)>,
    ) {
        match &term.kind {
            Term::OperatorValue {
                operator,
                fixity: Some(fixity),
            } => fixities.push((operator.clone(), *fixity, term.span.clone())),
            Term::Application {
                function,
                arguments,
            } => {
                self.collect_type_fixities(function, fixities);
                for argument in arguments {
                    self.collect_type_fixities(argument, fixities);
                }
            }
            Term::Tuple(elements) | Term::Set(elements) => {
                for element in elements {
                    self.collect_type_fixities(element, fixities);
                }
            }
            Term::SetBuilder {
                binding,
                proposition,
            } => {
                if let Some(annotation) = &binding.type_annotation {
                    self.collect_type_fixities(annotation, fixities);
                }
                self.collect_proposition_fixities(proposition, fixities);
            }
            Term::Lambda {
                type_annotation,
                body,
                ..
            } => {
                if let Some(annotation) = type_annotation {
                    self.collect_type_fixities(annotation, fixities);
                }
                if let Expression::Term(term) = body.as_ref() {
                    self.collect_type_fixities(term, fixities);
                }
                if let Expression::Proposition(proposition) = body.as_ref() {
                    self.collect_proposition_fixities(proposition, fixities);
                }
            }
            Term::Dot { base, .. }
            | Term::Prefix { operand: base, .. }
            | Term::Postfix { operand: base, .. } => {
                self.collect_type_fixities(base, fixities);
            }
            Term::Juxtaposition { left, right } | Term::Infix { left, right, .. } => {
                self.collect_type_fixities(left, fixities);
                self.collect_type_fixities(right, fixities);
            }
            Term::Arrow { domain, codomain } => {
                self.collect_type_fixities(domain, fixities);
                self.collect_type_fixities(codomain, fixities);
            }
            Term::TupleArrow { domains, codomain } => {
                for domain in domains {
                    self.collect_type_fixities(domain, fixities);
                }
                self.collect_type_fixities(codomain, fixities);
            }
            Term::Identifier(_)
            | Term::Number(_)
            | Term::String(_)
            | Term::Boolean(_)
            | Term::OperatorValue { fixity: None, .. } => {}
        }
    }

    fn collect_proposition_fixities(
        &self,
        proposition: &Node<Proposition>,
        fixities: &mut Vec<(String, Fixity, SourceSpan)>,
    ) {
        match &proposition.kind {
            Proposition::Term(term) => self.collect_type_fixities(term, fixities),
            Proposition::Equality { left, right, .. }
            | Proposition::FunctionType {
                domain: left,
                codomain: right,
            } => {
                self.collect_type_fixities(left, fixities);
                self.collect_type_fixities(right, fixities);
            }
            Proposition::Membership { term, set } => {
                self.collect_type_fixities(term, fixities);
                self.collect_type_fixities(set, fixities);
            }
            Proposition::Not(inner) => self.collect_proposition_fixities(inner, fixities),
            Proposition::And(values) | Proposition::Or(values) => {
                for value in values {
                    self.collect_proposition_fixities(value, fixities);
                }
            }
            Proposition::Implication { left, right }
            | Proposition::Biconditional { left, right } => {
                self.collect_proposition_fixities(left, fixities);
                self.collect_proposition_fixities(right, fixities);
            }
            Proposition::Forall { bindings, body } | Proposition::Exists { bindings, body, .. } => {
                for binding in bindings {
                    if let Some(annotation) = &binding.type_annotation {
                        self.collect_type_fixities(annotation, fixities);
                    }
                }
                self.collect_proposition_fixities(body, fixities);
            }
            Proposition::Identifier(_) | Proposition::Boolean(_) => {}
        }
    }

    fn check_fixity_set(
        &self,
        fixities: &[(String, Fixity, SourceSpan)],
    ) -> Result<(), ParseError> {
        let mut seen = HashSet::new();
        for (operator, _, span) in fixities {
            if self.current_scope_has_fixity(operator) || !seen.insert(operator) {
                return Err(ParseError {
                    position: token_position_from_span(span),
                    kind: ParseErrorKind::DuplicateFixity(operator.clone()),
                });
            }
        }
        Ok(())
    }

    fn install_fixities(
        &mut self,
        fixities: Vec<(String, Fixity, SourceSpan)>,
    ) -> Result<(), ParseError> {
        self.check_fixity_set(&fixities)?;
        let scope = self
            .scopes
            .last_mut()
            .expect("the root fixity scope always exists");
        for (operator, fixity, _) in fixities {
            scope.insert(operator, fixity);
        }
        Ok(())
    }

    fn parse_description_proposition(&mut self) -> Result<Node<Proposition>, ParseError> {
        if matches!(self.current().content, TokenKind::LBrace) {
            self.advance();
            let proposition = self.parse_proposition_bp(0)?;
            self.expect_kind(TokenKind::RBrace, "}")?;
            Ok(proposition)
        } else {
            self.expect_kind(TokenKind::Comma, ",")?;
            self.parse_proposition_bp(0)
        }
    }

    fn parse_proposition_bp(
        &mut self,
        min_precedence: u16,
    ) -> Result<Node<Proposition>, ParseError> {
        let mut left = self.parse_proposition_atom()?;
        loop {
            let (precedence, right_associative) = match self.current().content {
                TokenKind::And => (180, false),
                TokenKind::Or => (170, false),
                TokenKind::FatArrow => (160, true),
                TokenKind::DoubleArrow => (150, true),
                _ => break,
            };
            if precedence < min_precedence {
                break;
            }
            let operator = self.advance();
            let right = self.parse_proposition_bp(if right_associative {
                precedence
            } else {
                precedence + 1
            })?;
            let span = span_between_spans(&left.span, &right.span);
            left = match operator.content {
                TokenKind::And => {
                    let mut propositions = match left.kind {
                        Proposition::And(values) => values,
                        _ => vec![left],
                    };
                    propositions.push(right);
                    self.node(span, Proposition::And(propositions))
                }
                TokenKind::Or => {
                    let mut propositions = match left.kind {
                        Proposition::Or(values) => values,
                        _ => vec![left],
                    };
                    propositions.push(right);
                    self.node(span, Proposition::Or(propositions))
                }
                TokenKind::FatArrow => self.node(
                    span,
                    Proposition::Implication {
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                ),
                TokenKind::DoubleArrow => self.node(
                    span,
                    Proposition::Biconditional {
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                ),
                _ => unreachable!("only proposition operators are selected above"),
            };
        }
        Ok(left)
    }

    fn parse_proposition_atom(&mut self) -> Result<Node<Proposition>, ParseError> {
        if matches!(self.current().content, TokenKind::Not) {
            let start = self.advance();
            let proposition = self.parse_proposition_bp(190)?;
            return Ok(self.node(
                span_from_token_to_span(&start.position, &proposition.span),
                Proposition::Not(Box::new(proposition)),
            ));
        }
        if matches!(
            self.current().content,
            TokenKind::Forall | TokenKind::Exists | TokenKind::ExistsBang
        ) {
            return self.parse_quantified_proposition();
        }

        if matches!(self.current().content, TokenKind::LParen) {
            let cursor = self.cursor;
            let node_id = self.next_node_id;
            if let Ok(proposition) = self.try_parenthesized_proposition() {
                let continues_as_term = match self.current().content {
                    TokenKind::Eq
                    | TokenKind::NotEq
                    | TokenKind::Colon
                    | TokenKind::Arrow
                    | TokenKind::Dot
                    | TokenKind::LBracket => true,
                    TokenKind::Operator(ref operator) => self.lookup_fixity(operator).is_some(),
                    _ => self.starts_atom(),
                };
                if !continues_as_term {
                    return Ok(proposition);
                }
            }
            self.cursor = cursor;
            self.next_node_id = node_id;
        }

        let left = if matches!(self.current().content, TokenKind::LBrace) {
            let cursor = self.cursor;
            let node_id = self.next_node_id;
            match self.parse_term() {
                Ok(term) => term,
                Err(_) if matches!(self.current().content, TokenKind::Colon) => {
                    self.cursor = cursor;
                    self.next_node_id = node_id;
                    self.parse_set_builder()?
                }
                Err(error) => return Err(error),
            }
        } else if matches!(self.current().content, TokenKind::Lambda) {
            self.parse_lambda()?
        } else {
            self.parse_term()?
        };
        match self.current().content {
            TokenKind::Eq | TokenKind::NotEq => {
                let operator = self.advance();
                let right = self.parse_term()?;
                let span = span_between_spans(&left.span, &right.span);
                Ok(self.node(
                    span,
                    Proposition::Equality {
                        left,
                        right,
                        negated: matches!(operator.content, TokenKind::NotEq),
                    },
                ))
            }
            TokenKind::Colon => {
                self.advance();
                let set = self.parse_type()?;
                let span = span_between_spans(&left.span, &set.span);
                Ok(self.node(span, Proposition::Membership { term: left, set }))
            }
            TokenKind::Arrow => {
                self.advance();
                let codomain = self.parse_type()?;
                let span = span_between_spans(&left.span, &codomain.span);
                Ok(self.node(
                    span,
                    Proposition::FunctionType {
                        domain: left,
                        codomain,
                    },
                ))
            }
            _ => {
                let Node { id, span, kind } = left;
                match kind {
                    Term::Boolean(value) => Ok(self.node(span, Proposition::Boolean(value))),
                    Term::Identifier(name) => Ok(self.node(span, Proposition::Identifier(name))),
                    kind => Ok(self.node(span.clone(), Proposition::Term(Node { id, span, kind }))),
                }
            }
        }
    }

    fn try_parenthesized_proposition(&mut self) -> Result<Node<Proposition>, ParseError> {
        let opening = self.expect_kind(TokenKind::LParen, "(")?;
        let proposition = self.parse_proposition_bp(0)?;
        let closing = self.expect_kind(TokenKind::RParen, ")")?;
        let mut proposition = proposition;
        proposition.span = span_between(&opening.position, &closing.position);
        Ok(proposition)
    }

    fn parse_quantified_proposition(&mut self) -> Result<Node<Proposition>, ParseError> {
        let start = self.advance();
        let bindings = self.parse_quantifier_bindings()?;
        let fixities = self.fixities_from_bindings(&bindings)?;
        self.push_scope();
        let body_result = (|| {
            self.install_fixities(fixities)?;
            if matches!(self.current().content, TokenKind::LBrace) {
                self.advance();
                let body = self.parse_proposition_bp(0)?;
                self.expect_kind(TokenKind::RBrace, "}")?;
                Ok(body)
            } else {
                self.expect_kind(TokenKind::Comma, ",")?;
                self.parse_proposition_bp(140)
            }
        })();
        self.pop_scope();
        let body = body_result?;
        let span = span_from_token_to_span(&start.position, &body.span);
        let proposition = match start.content {
            TokenKind::Forall => Proposition::Forall {
                bindings,
                body: Box::new(body),
            },
            TokenKind::Exists | TokenKind::ExistsBang => Proposition::Exists {
                bindings,
                body: Box::new(body),
                unique: matches!(start.content, TokenKind::ExistsBang),
            },
            _ => unreachable!("quantifier token is matched above"),
        };
        Ok(self.node(span, proposition))
    }

    fn parse_quantifier_bindings(&mut self) -> Result<Vec<Binding>, ParseError> {
        let mut bindings = vec![self.parse_binding_group()?];
        while self.comma_starts_binding_group() {
            self.advance();
            bindings.push(self.parse_binding_group()?);
        }
        Ok(bindings)
    }

    fn parse_set_builder(&mut self) -> Result<Node<Term>, ParseError> {
        let opening = self.expect_kind(TokenKind::LBrace, "{")?;
        let variable = self.parse_term()?;
        self.expect_kind(TokenKind::Colon, ":")?;
        let domain = self.parse_term_until_operator("|")?;
        match self.current().content {
            TokenKind::Operator(ref operator) if operator == "|" => {
                self.advance();
            }
            _ => return Err(self.unexpected("'|' in a set builder")),
        }
        let proposition = self.parse_proposition_bp(0)?;
        let closing = self.expect_kind(TokenKind::RBrace, "}")?;
        let names = match variable.kind {
            Term::Identifier(name) => vec![name],
            _ => {
                return Err(ParseError {
                    position: token_position_from_span(&variable.span),
                    kind: ParseErrorKind::UnexpectedToken {
                        expected: "an identifier as a set-builder variable",
                        found: TokenKind::LBrace,
                    },
                });
            }
        };
        Ok(self.node(
            span_between(&opening.position, &closing.position),
            Term::SetBuilder {
                binding: Box::new(Binding {
                    names,
                    type_annotation: Some(domain),
                    proposition: None,
                }),
                proposition: Box::new(proposition),
            },
        ))
    }

    fn parse_lambda(&mut self) -> Result<Node<Term>, ParseError> {
        let start = self.expect_kind(TokenKind::Lambda, "lambda")?;
        let (parameter, _) = self.expect_identifier()?;
        let type_annotation = if matches!(self.current().content, TokenKind::Colon) {
            self.advance();
            Some(Box::new(self.parse_type()?))
        } else {
            None
        };
        self.expect_kind(TokenKind::LBrace, "{")?;
        let body = self.parse_expression()?;
        let end = self.expect_kind(TokenKind::RBrace, "}")?;
        Ok(self.node(
            span_between(&start.position, &end.position),
            Term::Lambda {
                parameter,
                type_annotation,
                body: Box::new(body),
            },
        ))
    }

    pub fn parse_fixity_block_complete(&mut self) -> Result<Vec<Node<LetBinding>>, ParseError> {
        self.expect_kind(TokenKind::LBrace, "{")?;
        self.push_scope();
        let result = (|| {
            let mut declarations = Vec::new();
            while !matches!(self.current().content, TokenKind::RBrace | TokenKind::Eof) {
                declarations.push(self.parse_local_fixity_statement()?);
            }
            self.expect_kind(TokenKind::RBrace, "}")?;
            if !matches!(self.current().content, TokenKind::Eof) {
                return Err(self.unexpected("end of input"));
            }
            Ok(declarations)
        })();
        self.pop_scope();
        result
    }

    pub fn parse_term(&mut self) -> Result<Node<Term>, ParseError> {
        self.parse_term_bp(0)
    }

    fn parse_term_until_operator(&mut self, operator: &str) -> Result<Node<Term>, ParseError> {
        self.operator_stops.push(operator.to_owned());
        let result = self.parse_term();
        self.operator_stops.pop();
        result
    }

    pub fn parse_term_complete(&mut self) -> Result<Node<Term>, ParseError> {
        let term = self.parse_term()?;
        if !matches!(self.current().content, TokenKind::Eof) {
            return Err(self.unexpected("end of input"));
        }
        Ok(term)
    }

    /// Parses a type-application fragment without activating its fixities in this parser scope.
    pub fn parse_type_application_complete(&mut self) -> Result<Node<Term>, ParseError> {
        let application = self.parse_type_application()?;
        if !matches!(self.current().content, TokenKind::Eof) {
            return Err(self.unexpected("end of input"));
        }
        Ok(application)
    }

    fn parse_type_application(&mut self) -> Result<Node<Term>, ParseError> {
        let start = self.current().position.clone();
        let mut function = match self.advance().content {
            TokenKind::Identifier(name) => self.node(token_span(&start), Term::Identifier(name)),
            TokenKind::Prop => self.node(token_span(&start), Term::Identifier("Prop".to_owned())),
            TokenKind::Set => self.node(token_span(&start), Term::Identifier("Set".to_owned())),
            other => {
                return Err(ParseError {
                    position: start,
                    kind: ParseErrorKind::UnexpectedToken {
                        expected: "a type constructor name",
                        found: other,
                    },
                });
            }
        };

        while matches!(self.current().content, TokenKind::Dot) {
            self.advance();
            let field_token = self.advance();
            let field = match field_token.content {
                TokenKind::Identifier(name) => name,
                other => {
                    return Err(ParseError {
                        position: field_token.position,
                        kind: ParseErrorKind::UnexpectedToken {
                            expected: "an identifier after '.'",
                            found: other,
                        },
                    });
                }
            };
            function = self.node(
                span_from_span_to_token(&function.span, &field_token.position),
                Term::Dot {
                    base: Box::new(function),
                    field,
                },
            );
        }

        self.expect_kind(TokenKind::LBracket, "[")?;
        if matches!(self.current().content, TokenKind::RBracket) {
            return Err(self.unexpected("a type argument"));
        }

        let mut arguments = Vec::new();
        let mut annotated_fixities = Vec::new();
        loop {
            if self.starts_fixity_keyword() {
                let fixity = self.parse_fixity_annotation()?;
                let (operator, operator_token) = match self.current().content.clone() {
                    TokenKind::Operator(operator) => (operator, self.advance()),
                    _ => return Err(self.unexpected("a custom operator token")),
                };
                arguments.push(self.node(
                    token_span(&operator_token.position),
                    Term::OperatorValue {
                        operator: operator.clone(),
                        fixity: Some(fixity),
                    },
                ));
                annotated_fixities.push((operator, fixity, operator_token.position));
            } else if let TokenKind::Operator(operator) = self.current().content.clone() {
                let token = self.advance();
                arguments.push(self.node(
                    token_span(&token.position),
                    Term::OperatorValue {
                        operator,
                        fixity: None,
                    },
                ));
            } else if self.looks_like_type_application() {
                arguments.push(self.parse_type_application()?);
            } else {
                arguments.push(self.parse_type()?);
            }

            if !matches!(self.current().content, TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        let end = self.expect_kind(TokenKind::RBracket, "]")?;

        let mut seen = HashSet::new();
        for (operator, _, position) in annotated_fixities {
            if !seen.insert(operator.clone()) {
                return Err(ParseError {
                    position,
                    kind: ParseErrorKind::DuplicateFixity(operator),
                });
            }
        }

        Ok(self.node(
            span_between(&start, &end.position),
            Term::Application {
                function: Box::new(function),
                arguments,
            },
        ))
    }

    fn parse_fixity_annotation(&mut self) -> Result<Fixity, ParseError> {
        let kind = match self.current().content {
            TokenKind::Infix => {
                self.advance();
                FixityKind::NonAssociative
            }
            TokenKind::Infixl => {
                self.advance();
                FixityKind::LeftAssociative
            }
            TokenKind::Infixr => {
                self.advance();
                FixityKind::RightAssociative
            }
            TokenKind::Prefix => {
                self.advance();
                FixityKind::Prefix
            }
            TokenKind::Postfix => {
                self.advance();
                FixityKind::Postfix
            }
            _ => return Err(self.unexpected("a fixity keyword")),
        };
        let precedence = self.parse_optional_precedence()?;
        Ok(kind.into_fixity(precedence))
    }

    fn parse_optional_precedence(&mut self) -> Result<u16, ParseError> {
        let TokenKind::Number(value) = self.current().content.clone() else {
            return Ok(DEFAULT_PRECEDENCE);
        };
        let token = self.advance();
        let parsed = value
            .parse::<u16>()
            .ok()
            .filter(|number| (1..=199).contains(number));
        let Some(precedence) = parsed.filter(|_| !value.contains('.')) else {
            return Err(ParseError {
                position: token.position,
                kind: ParseErrorKind::InvalidPrecedence(value),
            });
        };
        Ok(precedence)
    }

    fn parse_local_fixity_statement(&mut self) -> Result<Node<LetBinding>, ParseError> {
        if self.scopes.len() <= 1 {
            return Err(ParseError {
                position: self.current().position.clone(),
                kind: ParseErrorKind::LocalConstructOutsideBlock,
            });
        }
        let start = self.expect_keyword(TokenKind::Let, "let")?;
        let fixity = self.parse_fixity_annotation()?;

        let (operator, operator_token) = match self.current().content.clone() {
            TokenKind::Operator(operator) => (operator, self.advance()),
            _ => return Err(self.unexpected("a custom operator token")),
        };

        if self.current_scope_has_fixity(&operator) {
            return Err(ParseError {
                position: operator_token.position,
                kind: ParseErrorKind::DuplicateFixity(operator),
            });
        }

        let target = if matches!(self.current().content, TokenKind::Eq) {
            self.advance();
            Some(self.parse_term()?)
        } else {
            None
        };
        let end = self.expect_kind(TokenKind::Semi, ";")?;

        self.scopes
            .last_mut()
            .expect("the root fixity scope always exists")
            .insert(operator.clone(), fixity);

        Ok(self.node(
            span_between(&start.position, &end.position),
            LetBinding::OperatorFixity {
                operator,
                fixity,
                target,
            },
        ))
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) -> bool {
        if self.scopes.len() <= 1 {
            return false;
        }
        self.scopes.pop();
        true
    }

    fn parse_term_bp(&mut self, min_precedence: u16) -> Result<Node<Term>, ParseError> {
        let mut left = self.parse_prefix_or_atom()?;
        let mut previous_infix: Option<(u16, bool)> = None;

        loop {
            if let TokenKind::Operator(operator) = self.current().content.clone() {
                if self
                    .operator_stops
                    .iter()
                    .rev()
                    .any(|stop| stop == &operator)
                {
                    break;
                }
                match self.lookup_fixity(&operator) {
                    Some(Fixity::Postfix { precedence }) if precedence >= min_precedence => {
                        let operator_token = self.advance();
                        left = self.node(
                            span_from_span_to_token(&left.span, &operator_token.position),
                            Term::Postfix {
                                operator,
                                operand: Box::new(left),
                            },
                        );
                        previous_infix = None;
                        continue;
                    }
                    Some(Fixity::Postfix { .. }) => break,
                    Some(Fixity::Infix {
                        precedence,
                        associativity,
                    }) if precedence >= min_precedence => {
                        let non_associative = associativity == Associativity::Non;
                        if let Some((previous_precedence, previous_non_associative)) =
                            previous_infix
                        {
                            if previous_precedence == precedence
                                && (previous_non_associative || non_associative)
                            {
                                return Err(ParseError {
                                    position: self.current().position.clone(),
                                    kind: ParseErrorKind::InvalidOperatorUse(operator),
                                });
                            }
                        }

                        self.advance();
                        let right_min_precedence = match associativity {
                            Associativity::Left | Associativity::Non => precedence + 1,
                            Associativity::Right => precedence,
                        };
                        let right = self.parse_term_bp(right_min_precedence)?;
                        left = self.node(
                            span_between_spans(&left.span, &right.span),
                            Term::Infix {
                                operator,
                                associativity,
                                left: Box::new(left),
                                right: Box::new(right),
                            },
                        );
                        previous_infix = Some((precedence, non_associative));
                        continue;
                    }
                    Some(Fixity::Infix { .. }) => break,
                    Some(_) => {
                        return Err(ParseError {
                            position: self.current().position.clone(),
                            kind: ParseErrorKind::InvalidOperatorUse(operator),
                        });
                    }
                    None => {
                        return Err(ParseError {
                            position: self.current().position.clone(),
                            kind: ParseErrorKind::MissingFixity(operator),
                        });
                    }
                }
            }

            if JUXTAPOSITION_PRECEDENCE >= min_precedence
                && self.starts_atom()
                && !(self.lbrace_juxtaposition_stops > 0
                    && matches!(self.current().content, TokenKind::LBrace))
            {
                let right = self.parse_term_bp(JUXTAPOSITION_PRECEDENCE + 1)?;
                left = self.node(
                    span_between_spans(&left.span, &right.span),
                    Term::Juxtaposition {
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                );
                previous_infix = None;
                continue;
            }

            break;
        }

        Ok(left)
    }

    fn parse_prefix_or_atom(&mut self) -> Result<Node<Term>, ParseError> {
        if let TokenKind::Operator(operator) = self.current().content.clone() {
            match self.lookup_fixity(&operator) {
                Some(Fixity::Prefix { precedence }) => {
                    let start = self.advance();
                    let operand = self.parse_term_bp(precedence)?;
                    return Ok(self.node(
                        span_from_token_to_span(&start.position, &operand.span),
                        Term::Prefix {
                            operator,
                            operand: Box::new(operand),
                        },
                    ));
                }
                Some(_) => {
                    return Err(ParseError {
                        position: self.current().position.clone(),
                        kind: ParseErrorKind::InvalidOperatorUse(operator),
                    });
                }
                None => {
                    return Err(ParseError {
                        position: self.current().position.clone(),
                        kind: ParseErrorKind::MissingFixity(operator),
                    });
                }
            }
        }

        self.parse_atom_with_suffixes()
    }

    fn parse_atom_with_suffixes(&mut self) -> Result<Node<Term>, ParseError> {
        let token = self.advance();
        let mut term = match token.content {
            TokenKind::Identifier(name) => {
                self.node(token_span(&token.position), Term::Identifier(name))
            }
            TokenKind::Number(number) => {
                self.node(token_span(&token.position), Term::Number(number))
            }
            TokenKind::String(value) => self.node(token_span(&token.position), Term::String(value)),
            TokenKind::Prop => self.node(
                token_span(&token.position),
                Term::Identifier("Prop".to_owned()),
            ),
            TokenKind::Set => self.node(
                token_span(&token.position),
                Term::Identifier("Set".to_owned()),
            ),
            TokenKind::True => self.node(token_span(&token.position), Term::Boolean(true)),
            TokenKind::False => self.node(token_span(&token.position), Term::Boolean(false)),
            TokenKind::LParen => self.parse_parenthesized(token)?,
            TokenKind::LBrace => self.parse_set_literal(token)?,
            other => {
                self.cursor = self.cursor.saturating_sub(1);
                return Err(ParseError {
                    position: self.current().position.clone(),
                    kind: ParseErrorKind::UnexpectedToken {
                        expected: "a term",
                        found: other,
                    },
                });
            }
        };

        loop {
            match self.current().content {
                TokenKind::Dot => {
                    self.advance();
                    let (field, field_end) = if matches!(self.current().content, TokenKind::LParen)
                    {
                        self.advance();
                        let operator_token = self.advance();
                        let field = match operator_token.content {
                            TokenKind::Operator(operator) => operator,
                            other => {
                                return Err(ParseError {
                                    position: operator_token.position,
                                    kind: ParseErrorKind::UnexpectedToken {
                                        expected: "a custom operator between parentheses",
                                        found: other,
                                    },
                                });
                            }
                        };
                        let closing = self.expect_kind(TokenKind::RParen, ")")?;
                        (field, closing.position)
                    } else {
                        let field_token = self.advance();
                        let field = match field_token.content {
                            TokenKind::Identifier(field) => field,
                            other => {
                                return Err(ParseError {
                                    position: field_token.position,
                                    kind: ParseErrorKind::UnexpectedToken {
                                        expected: "an identifier after '.'",
                                        found: other,
                                    },
                                });
                            }
                        };
                        (field, field_token.position)
                    };
                    term = self.node(
                        span_from_span_to_token(&term.span, &field_end),
                        Term::Dot {
                            base: Box::new(term),
                            field,
                        },
                    );
                }
                TokenKind::LBracket => {
                    self.advance();
                    let arguments = self.parse_term_sequence(TokenKind::RBracket)?;
                    let end = self.expect_kind(TokenKind::RBracket, "]")?;
                    term = self.node(
                        span_from_span_to_token(&term.span, &end.position),
                        Term::Application {
                            function: Box::new(term),
                            arguments,
                        },
                    );
                }
                _ => break,
            }
        }

        Ok(term)
    }

    fn parse_parenthesized(&mut self, opening: Token) -> Result<Node<Term>, ParseError> {
        if matches!(self.current().content, TokenKind::RParen) {
            let end = self.advance();
            return Ok(self.node(
                span_between(&opening.position, &end.position),
                Term::Tuple(Vec::new()),
            ));
        }

        let mut first = self.parse_term()?;
        if matches!(self.current().content, TokenKind::Comma) {
            let mut elements = vec![first];
            while matches!(self.current().content, TokenKind::Comma) {
                self.advance();
                elements.push(self.parse_term()?);
            }
            let end = self.expect_kind(TokenKind::RParen, ")")?;
            Ok(self.node(
                span_between(&opening.position, &end.position),
                Term::Tuple(elements),
            ))
        } else {
            let end = self.expect_kind(TokenKind::RParen, ")")?;
            first.span = span_between(&opening.position, &end.position);
            Ok(first)
        }
    }

    fn parse_set_literal(&mut self, opening: Token) -> Result<Node<Term>, ParseError> {
        let elements = self.parse_term_sequence(TokenKind::RBrace)?;
        let end = self.expect_kind(TokenKind::RBrace, "}")?;
        Ok(self.node(
            span_between(&opening.position, &end.position),
            Term::Set(elements),
        ))
    }

    fn parse_term_sequence(&mut self, closing: TokenKind) -> Result<Vec<Node<Term>>, ParseError> {
        if self.current().content == closing {
            return Err(self.unexpected("a term"));
        }

        let mut terms = vec![self.parse_term()?];
        while matches!(self.current().content, TokenKind::Comma) {
            self.advance();
            terms.push(self.parse_term()?);
        }
        Ok(terms)
    }

    fn expect_keyword(
        &mut self,
        expected_kind: TokenKind,
        expected_name: &'static str,
    ) -> Result<Token, ParseError> {
        self.expect_kind(expected_kind, expected_name)
    }

    fn expect_kind(
        &mut self,
        expected_kind: TokenKind,
        expected_name: &'static str,
    ) -> Result<Token, ParseError> {
        if std::mem::discriminant(&self.current().content) == std::mem::discriminant(&expected_kind)
        {
            Ok(self.advance())
        } else {
            Err(self.unexpected(expected_name))
        }
    }

    fn advance(&mut self) -> Token {
        let token = self.current().clone();
        if !matches!(token.content, TokenKind::Eof) {
            self.cursor += 1;
        }
        token
    }

    fn current(&self) -> &Token {
        &self.tokens[self.cursor.min(self.tokens.len() - 1)]
    }

    fn starts_atom(&self) -> bool {
        matches!(
            self.current().content,
            TokenKind::Identifier(_)
                | TokenKind::Number(_)
                | TokenKind::String(_)
                | TokenKind::True
                | TokenKind::False
                | TokenKind::LParen
                | TokenKind::LBrace
        ) || matches!(
            &self.current().content,
            TokenKind::Operator(operator)
                if matches!(self.lookup_fixity(operator), Some(Fixity::Prefix { .. }))
        )
    }

    fn starts_fixity_keyword(&self) -> bool {
        self.starts_fixity_keyword_at(0)
    }

    fn starts_fixity_keyword_at(&self, offset: usize) -> bool {
        matches!(
            self.kind_at(offset),
            Some(
                TokenKind::Infix
                    | TokenKind::Infixl
                    | TokenKind::Infixr
                    | TokenKind::Prefix
                    | TokenKind::Postfix
            )
        )
    }

    fn looks_like_type_application(&self) -> bool {
        let mut offset = 0;
        if !self.is_type_name_at(offset) {
            return false;
        }
        offset += 1;
        while self.kind_at(offset) == Some(&TokenKind::Dot)
            && matches!(self.kind_at(offset + 1), Some(TokenKind::Identifier(_)))
        {
            offset += 2;
        }
        self.kind_at(offset) == Some(&TokenKind::LBracket)
    }

    fn is_type_name_at(&self, offset: usize) -> bool {
        matches!(
            self.kind_at(offset),
            Some(TokenKind::Identifier(_)) | Some(TokenKind::Prop) | Some(TokenKind::Set)
        )
    }

    fn kind_at(&self, offset: usize) -> Option<&TokenKind> {
        self.tokens
            .get(self.cursor.saturating_add(offset))
            .map(|token| &token.content)
    }

    fn lookup_fixity(&self, operator: &str) -> Option<Fixity> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(operator).copied())
    }

    fn current_scope_has_fixity(&self, operator: &str) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| scope.contains_key(operator))
    }

    fn node<T>(&mut self, span: SourceSpan, kind: T) -> Node<T> {
        let id = NodeId(self.next_node_id);
        self.next_node_id = self.next_node_id.saturating_add(1);
        Node { id, span, kind }
    }

    fn unexpected(&self, expected: &'static str) -> ParseError {
        ParseError {
            position: self.current().position.clone(),
            kind: ParseErrorKind::UnexpectedToken {
                expected,
                found: self.current().content.clone(),
            },
        }
    }
}

#[derive(Clone, Copy)]
enum FixityKind {
    NonAssociative,
    LeftAssociative,
    RightAssociative,
    Prefix,
    Postfix,
}

impl FixityKind {
    fn into_fixity(self, precedence: u16) -> Fixity {
        match self {
            Self::NonAssociative => Fixity::Infix {
                precedence,
                associativity: Associativity::Non,
            },
            Self::LeftAssociative => Fixity::Infix {
                precedence,
                associativity: Associativity::Left,
            },
            Self::RightAssociative => Fixity::Infix {
                precedence,
                associativity: Associativity::Right,
            },
            Self::Prefix => Fixity::Prefix { precedence },
            Self::Postfix => Fixity::Postfix { precedence },
        }
    }
}

fn token_span(position: &TokenPosition) -> SourceSpan {
    SourceSpan {
        file_id: position.file_id,
        start_char: position.index,
        end_char: position.index.saturating_add(position.length),
        start_line: position.line,
        start_column: position.column,
    }
}

fn span_between(start: &TokenPosition, end: &TokenPosition) -> SourceSpan {
    SourceSpan {
        file_id: start.file_id,
        start_char: start.index,
        end_char: end.index.saturating_add(end.length),
        start_line: start.line,
        start_column: start.column,
    }
}

fn span_between_spans(start: &SourceSpan, end: &SourceSpan) -> SourceSpan {
    SourceSpan {
        file_id: start.file_id,
        start_char: start.start_char,
        end_char: end.end_char,
        start_line: start.start_line,
        start_column: start.start_column,
    }
}

fn span_from_token_to_span(start: &TokenPosition, end: &SourceSpan) -> SourceSpan {
    SourceSpan {
        file_id: start.file_id,
        start_char: start.index,
        end_char: end.end_char,
        start_line: start.line,
        start_column: start.column,
    }
}

fn span_from_span_to_token(start: &SourceSpan, end: &TokenPosition) -> SourceSpan {
    SourceSpan {
        file_id: start.file_id,
        start_char: start.start_char,
        end_char: end.index.saturating_add(end.length),
        start_line: start.start_line,
        start_column: start.start_column,
    }
}

fn token_position_from_span(span: &SourceSpan) -> TokenPosition {
    TokenPosition {
        file_id: span.file_id,
        index: span.start_char,
        column: span.start_column,
        line: span.start_line,
        length: span.end_char.saturating_sub(span.start_char),
    }
}

#[cfg(test)]
mod tests {
    use crate::syntax::{
        ast::{Declaration, Expression, Proposition, Statement, TheoremKind},
        lexer::Lexer,
        token::FileID,
    };

    use super::*;

    fn parser(source: &str) -> Parser {
        Parser::new(Lexer::lex(source, FileID(1)).unwrap())
    }

    fn block_parser(source: &str) -> Parser {
        let mut parser = Parser::new(Lexer::lex(source, FileID(1)).unwrap());
        parser.push_scope();
        parser
    }

    #[test]
    fn rejects_local_fixity_statement_at_file_scope() {
        let mut parser = parser("let infixl 50 +;");
        assert_eq!(
            parser.parse_local_fixity_statement().unwrap_err().kind,
            ParseErrorKind::LocalConstructOutsideBlock
        );
    }

    #[test]
    fn parses_local_fixity_and_left_associative_chain() {
        let mut parser = block_parser("let infixl 60 ==; a == b == c");
        parser.parse_local_fixity_statement().unwrap();
        let term = parser.parse_term_complete().unwrap();

        let Term::Infix {
            operator,
            left,
            associativity,
            ..
        } = term.kind
        else {
            panic!("expected an infix term");
        };
        assert_eq!(operator, "==");
        assert_eq!(associativity, Associativity::Left);
        assert!(matches!(left.kind, Term::Infix { .. }));
    }

    #[test]
    fn parses_right_associative_chain() {
        let mut parser = block_parser("let infixr 40 ^; a ^ b ^ c");
        parser.parse_local_fixity_statement().unwrap();
        let term = parser.parse_term_complete().unwrap();
        let Term::Infix { right, .. } = term.kind else {
            panic!("expected an infix term");
        };
        assert!(matches!(right.kind, Term::Infix { .. }));
    }

    #[test]
    fn parses_fixity_annotated_type_arguments() {
        let mut parser = parser("Group[infix *]");
        let application = parser.parse_type_application_complete().unwrap();

        assert!(matches!(
            application.kind,
            Term::Application { ref arguments, .. }
                if matches!(
                    arguments[0].kind,
                    Term::OperatorValue {
                        fixity: Some(Fixity::Infix {
                            precedence: 50,
                            associativity: Associativity::Non
                        }),
                        ..
                    }
                )
        ));
        assert_eq!(parser.lookup_fixity("*"), None);
    }

    #[test]
    fn rejects_reserved_operator_token_in_fixity_declaration() {
        let mut parser = block_parser("let infixl 50 =;");
        let error = parser.parse_local_fixity_statement().unwrap_err();
        assert!(matches!(
            error.kind,
            ParseErrorKind::UnexpectedToken {
                expected: "a custom operator token",
                found: TokenKind::Eq,
            }
        ));
    }

    #[test]
    fn rejects_precedence_outside_the_custom_range() {
        let mut parser = block_parser("let infixl 200 ==;");
        assert!(matches!(
            parser.parse_local_fixity_statement().unwrap_err().kind,
            ParseErrorKind::InvalidPrecedence(value) if value == "200"
        ));
    }

    #[test]
    fn parses_precedence_and_application_on_arbitrary_atom() {
        let mut parser = block_parser("let infixl 50 +; let infixl 60 *; (f[x]).field[y] + a * b");
        parser.parse_local_fixity_statement().unwrap();
        parser.parse_local_fixity_statement().unwrap();
        let term = parser.parse_term_complete().unwrap();

        let Term::Infix { left, right, .. } = term.kind else {
            panic!("expected an infix term");
        };
        assert!(matches!(right.kind, Term::Infix { operator, .. } if operator == "*"));
        assert!(matches!(
            left.kind,
            Term::Application { function, .. }
                if matches!(function.kind, Term::Dot { .. })
        ));
    }

    #[test]
    fn parses_operator_alias_target() {
        let mut parser = block_parser("let infixl 50 * = G.(*);");
        let binding = parser.parse_local_fixity_statement().unwrap();
        let LetBinding::OperatorFixity {
            operator, target, ..
        } = binding.kind
        else {
            panic!("expected an operator fixity binding");
        };
        assert_eq!(operator, "*");
        assert!(matches!(
            target.unwrap().kind,
            Term::Dot { field, .. } if field == "*"
        ));
    }

    #[test]
    fn parses_prefix_and_postfix_fixities() {
        let mut parser = block_parser("let prefix 70 !; let postfix 80 ?; !a?");
        parser.parse_local_fixity_statement().unwrap();
        parser.parse_local_fixity_statement().unwrap();
        let term = parser.parse_term_complete().unwrap();
        assert!(matches!(
            term.kind,
            Term::Prefix { operand, .. } if matches!(operand.kind, Term::Postfix { .. })
        ));
    }

    #[test]
    fn rejects_chained_non_associative_operators() {
        let mut parser = block_parser("let infix 50 ~~; a ~~ b ~~ c");
        parser.parse_local_fixity_statement().unwrap();
        let error = parser.parse_term_complete().unwrap_err();
        assert!(matches!(
            error.kind,
            ParseErrorKind::InvalidOperatorUse(operator) if operator == "~~"
        ));
    }

    #[test]
    fn nested_fixity_scopes_shadow_without_leaking() {
        let mut parser = block_parser("let infixl 50 +; a + b");
        parser.parse_local_fixity_statement().unwrap();
        parser.push_scope();
        parser.scopes.last_mut().unwrap().insert(
            "+".to_owned(),
            Fixity::Infix {
                precedence: 60,
                associativity: Associativity::Right,
            },
        );
        parser.pop_scope();
        let term = parser.parse_term_complete().unwrap();
        assert!(matches!(
            term.kind,
            Term::Infix {
                associativity: Associativity::Left,
                ..
            }
        ));
    }

    #[test]
    fn fixity_blocks_are_local_and_do_not_change_root_scope() {
        let mut parser = parser("{ let infixl 50 ==; }");
        let declarations = parser.parse_fixity_block_complete().unwrap();
        assert_eq!(declarations.len(), 1);
        assert_eq!(parser.lookup_fixity("=="), None);
    }

    #[test]
    fn parses_file_declarations_and_keeps_top_level_distinct_from_blocks() {
        let source = r#"
            use logic.core as Core;
            define identity[x : Set] : Set {
                let y : Set;
                then x = x as reflexive;
            }
            axiom define successor[x : Set] : Set;
            axiom theorem excluded_middle {
                suppose P : Prop;
            }
            theorem identity_proof {
                suppose P : Prop;
            } proof {
                then P;
            }
        "#;
        let mut parser = parser(source);
        let file = parser.parse_file_complete().unwrap();
        assert_eq!(file.kind.declarations.len(), 5);
        assert!(matches!(
            file.kind.declarations[0].kind,
            Declaration::Use { .. }
        ));
        assert!(matches!(
            file.kind.declarations[3].kind,
            Declaration::AxiomTheorem { .. }
        ));
        assert!(matches!(
            file.kind.declarations[4].kind,
            Declaration::Theorem {
                kind: TheoremKind::Theorem,
                ..
            }
        ));
    }

    #[test]
    fn definition_parameter_fixity_is_active_only_in_its_body() {
        let source = r#"
            define commutative[G : Group[infixl 50 *]] : Prop {
                then forall a, b : G { a * b = b * a };
            }
        "#;
        let mut parser = parser(source);
        let file = parser.parse_file_complete().unwrap();
        assert_eq!(file.kind.declarations.len(), 1);
        assert!(parser.lookup_fixity("*").is_none());
    }

    #[test]
    fn suppose_type_fixity_is_active_after_that_statement() {
        let source = r#"
            theorem local_operator {
                suppose G : Group[infixl 50 +];
                then a + b = c;
            } proof {
                sorry;
            }
        "#;
        let mut parser = parser(source);
        let file = parser.parse_file_complete().unwrap();
        let Declaration::Theorem { signature, .. } = &file.kind.declarations[0].kind else {
            panic!("expected a theorem declaration");
        };
        assert!(matches!(signature[1].kind, Statement::Then { .. }));
    }

    #[test]
    fn parses_boolean_precedence_and_quantifiers() {
        let source = r#"
            theorem logic {
                suppose P : Prop;
            } proof {
                then forall x : Set {
                    not x = x and exists! y : Set { y = y } or P
                };
            }
        "#;
        let mut parser = parser(source);
        let file = parser.parse_file_complete().unwrap();
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected a theorem with a proof");
        };
        let Statement::Then { proposition, .. } = &proof[0].kind else {
            panic!("expected a then statement");
        };
        assert!(matches!(proposition.kind, Proposition::Forall { .. }));
    }

    #[test]
    fn parses_function_types_and_set_builders() {
        let source = r#"
            axiom define choose[x : (Set, Set) -> Set] : Set;
            theorem comprehension {
                suppose P : Prop;
            } proof {
                then { x : Set | x = x };
            }
        "#;
        let mut parser = parser(source);
        let file = parser.parse_file_complete().unwrap();
        assert!(matches!(
            file.kind.declarations[0].kind,
            Declaration::AxiomDefine { .. }
        ));
    }

    #[test]
    fn parses_equalities_with_set_and_boolean_terms() {
        let source = r#"
            theorem term_equalities {} proof {
                then {a} = {b};
                then true = false;
                then (f)[x] = y;
            }
        "#;
        let mut parser = parser(source);
        let file = parser.parse_file_complete().unwrap();
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected a theorem with a proof");
        };
        assert!(proof.iter().all(|statement| matches!(
            statement.kind,
            Statement::Then {
                proposition: Node {
                    kind: Proposition::Equality { .. },
                    ..
                },
                ..
            }
        )));
        let Statement::Then { proposition, .. } = &proof[2].kind else {
            panic!("expected an equality statement");
        };
        assert!(matches!(
            proposition.kind,
            Proposition::Equality {
                left: Node {
                    kind: Term::Application { .. },
                    ..
                },
                ..
            }
        ));
    }

    #[test]
    fn parses_definition_values_as_terms_or_propositions() {
        let source = r#"
            define pair[a, b] := {a, b};
            define reflexive[x : Set] := x = x;
        "#;
        let mut parser = parser(source);
        let file = parser.parse_file_complete().unwrap();
        let Declaration::Define {
            value: Some(Expression::Term(_)),
            ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected a term definition");
        };
        let Declaration::Define {
            value: Some(Expression::Proposition(_)),
            ..
        } = &file.kind.declarations[1].kind
        else {
            panic!("expected a proposition definition");
        };
    }
}
