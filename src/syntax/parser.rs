//! Parse tokens into surface syntax, tracking operator fixity as scopes change.
//!
//! Logical connectives have fixed precedence; other operators use declarations
//! and imported fixities. Name lookup and type checking happen after parsing.

use std::collections::{HashMap, HashSet};

use crate::syntax::{
    ast::{
        Associativity, AstFile, Declaration, Expression, Fixity, IntroducedSymbol, Node, NodeId,
        OperatorAlias, OperatorForm, OperatorImport, Quantifier, SourceSpan, Statement,
        TheoremKind,
    },
    token::{FileID, Token, TokenKind, TokenPosition},
};

const DEFAULT_PRECEDENCE: u16 = 50;
const COMPARISON_PRECEDENCE: u16 = 20;
const ARROW_PRECEDENCE: u16 = 30;
// Bound both recursive parsing and the depth of the resulting expression tree.
const MAX_PARSE_DEPTH: usize = 56;
const MAX_EXPRESSION_DEPTH: usize = 128;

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
    BuiltinOperatorRebinding(String),
    MissingFixity(String),
    MissingImportFixity(String),
    InvalidOperatorUse(String),
    NestingLimitExceeded,
}

#[derive(Debug, Clone)]
pub struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
    // Fixities apply from their introduction onward in their lexical scope.
    scopes: Vec<HashMap<String, OperatorFixities>>,
    next_node_id: u32,
    parse_depth: usize,
    expression_depths: HashMap<NodeId, usize>,
    // The key is the character offset of an import declaration.
    imported_fixities: Option<HashMap<u32, Vec<(String, Fixity)>>>,
    scanning_headers: bool,
}

type OperatorFixity = (String, Fixity, SourceSpan);

#[derive(Clone)]
pub(crate) struct ModuleHeaders {
    pub operators: Vec<Node<IntroducedSymbol>>,
    pub imports: Vec<Node<Declaration>>,
    pub declarations: HashSet<String>,
}

#[derive(Debug, Clone, Copy, Default)]
struct OperatorFixities {
    prefix: Option<Fixity>,
    // Infix and postfix share a position and cannot coexist in one scope.
    trailing: Option<Fixity>,
}

struct Introduction {
    symbols: Vec<Node<IntroducedSymbol>>,
    condition: Node<Expression>,
    label: Option<String>,
    sources: Vec<Vec<String>>,
    body: Option<Vec<Node<Statement>>>,
    end: Token,
}

impl Parser {
    pub fn new(mut tokens: Vec<Token>) -> Self {
        if !matches!(
            tokens.last().map(|token| &token.content),
            Some(TokenKind::Eof)
        ) {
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
            next_node_id: 0,
            parse_depth: 0,
            expression_depths: HashMap::new(),
            imported_fixities: None,
            scanning_headers: false,
        }
    }

    pub(crate) fn with_imported_fixities(
        mut self,
        fixities: HashMap<u32, Vec<(String, Fixity)>>,
    ) -> Self {
        self.imported_fixities = Some(fixities);
        self
    }

    pub(crate) fn scan_headers(mut self) -> Result<ModuleHeaders, ParseError> {
        // Gather top-level imports and exports without parsing expressions:
        // their fixities may depend on headers from other modules.
        self.scanning_headers = true;
        let mut headers = ModuleHeaders {
            operators: Vec::new(),
            imports: Vec::new(),
            declarations: HashSet::new(),
        };
        let mut depth = 0usize;
        let mut in_definition = false;
        while !matches!(self.current().content, TokenKind::Eof) {
            match self.current().content {
                TokenKind::Import if depth == 0 => {
                    in_definition = false;
                    headers.imports.push(self.parse_import()?);
                }
                TokenKind::Define if depth == 0 => {
                    in_definition = true;
                    self.advance();
                    let first = self.parse_introduced_symbol()?;
                    for symbol in self.parse_remaining_symbols(first)? {
                        match &symbol.kind {
                            IntroducedSymbol::Identifier(name) => {
                                headers.declarations.insert(name.clone());
                            }
                            IntroducedSymbol::Operator { .. } => headers.operators.push(symbol),
                        }
                    }
                }
                TokenKind::Theorem | TokenKind::Lemma | TokenKind::Corollary if depth == 0 => {
                    in_definition = false;
                    self.advance();
                    headers.declarations.insert(self.expect_identifier()?.0);
                }
                TokenKind::Proof | TokenKind::Axiom if depth == 0 => {
                    in_definition = false;
                    self.advance();
                }
                TokenKind::As if depth == 0 && in_definition => {
                    self.advance();
                    headers.declarations.insert(self.expect_identifier()?.0);
                }
                TokenKind::Semi if depth == 0 => {
                    in_definition = false;
                    self.advance();
                }
                TokenKind::LBrace | TokenKind::LBracket | TokenKind::LParen => {
                    depth += 1;
                    self.advance();
                }
                TokenKind::RBrace | TokenKind::RBracket | TokenKind::RParen => {
                    depth = depth.saturating_sub(1);
                    self.advance();
                }
                _ => {
                    self.advance();
                }
            }
        }
        Ok(headers)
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

    pub fn parse_expression_complete(&mut self) -> Result<Node<Expression>, ParseError> {
        let expression = self.parse_expression()?;
        self.expect_kind(TokenKind::Eof, "end of input")?;
        Ok(expression)
    }

    pub fn parse_term_complete(&mut self) -> Result<Node<Expression>, ParseError> {
        let expression = self.parse_operator_expr(0, None)?;
        self.expect_kind(TokenKind::Eof, "end of input")?;
        Ok(expression)
    }

    pub fn parse_type_complete(&mut self) -> Result<Node<Expression>, ParseError> {
        self.parse_expression_complete()
    }

    fn parse_declaration(&mut self) -> Result<Node<Declaration>, ParseError> {
        match self.current().content {
            TokenKind::Import => self.parse_import(),
            TokenKind::Define => self.parse_define(),
            TokenKind::Theorem | TokenKind::Lemma | TokenKind::Corollary => self.parse_theorem(),
            TokenKind::Proof => self.parse_proof(),
            TokenKind::Axiom => self.parse_axiom(),
            _ => Err(self.unexpected("a top-level declaration")),
        }
    }

    fn parse_import(&mut self) -> Result<Node<Declaration>, ParseError> {
        let start = self.expect_kind(TokenKind::Import, "import")?;
        let mut path = vec![self.expect_identifier()?.0];
        let mut imported_operator = None;
        while matches!(self.current().content, TokenKind::Dot) {
            self.advance();
            if matches!(self.current().content, TokenKind::LParen) {
                let opening = self.advance();
                let fixity = if self.starts_fixity() {
                    Some(self.parse_fixity()?)
                } else {
                    None
                };
                let name = self
                    .current_operator()
                    .ok_or_else(|| self.unexpected("an operator"))?;
                if fixity.is_some() && Self::builtin_fixity(&name).is_some() {
                    return Err(self.operator_error(ParseErrorKind::BuiltinOperatorRebinding(name)));
                }
                self.advance();
                let end = self.expect_kind(TokenKind::RParen, ")")?;
                imported_operator =
                    Some((name, fixity, span_between(&opening.position, &end.position)));
                break;
            }
            path.push(self.expect_identifier()?.0);
        }
        let operator_alias =
            if imported_operator.is_some() && matches!(self.current().content, TokenKind::As) {
                self.advance();
                let start = self.current().position.clone();
                if !self.starts_fixity() {
                    return Err(self.unexpected("an operator fixity"));
                }
                let fixity = self.parse_fixity()?;
                let (name, end) = self.parse_introduced_operator()?;
                Some(self.node(
                    span_between(&start, &end.position),
                    OperatorAlias {
                        operator: name,
                        fixity,
                    },
                ))
            } else {
                None
            };
        let operator = imported_operator.map(|(name, fixity, span)| {
            self.node(
                span,
                OperatorImport {
                    operator: name,
                    fixity,
                    alias: operator_alias,
                },
            )
        });
        let alias = if operator.is_none() {
            self.parse_label()?
        } else {
            None
        };
        let end = self.expect_kind(TokenKind::Semi, ";")?;
        if !self.scanning_headers
            && let Some(operator) = &operator
        {
            // Install inherited fixities at this import, not earlier in the file.
            // A standalone parser can install an explicit override without loading modules.
            let fixities = if let Some(imported) = &self.imported_fixities {
                Some(
                    imported
                        .get(&start.position.index)
                        .cloned()
                        .ok_or_else(|| ParseError {
                            position: token_position_from_span(&operator.span),
                            kind: ParseErrorKind::MissingImportFixity(
                                operator.kind.operator.clone(),
                            ),
                        })?,
                )
            } else {
                operator
                    .kind
                    .alias
                    .as_ref()
                    .map(|alias| vec![(alias.kind.operator.clone(), alias.kind.fixity)])
            };
            if let Some(fixities) = fixities {
                self.install_fixities(
                    fixities
                        .into_iter()
                        .map(|(name, fixity)| (name, fixity, operator.span.clone()))
                        .collect(),
                )?;
            }
        }
        Ok(self.node(
            span_between(&start.position, &end.position),
            Declaration::Import {
                path,
                alias,
                operator,
            },
        ))
    }

    fn parse_define(&mut self) -> Result<Node<Declaration>, ParseError> {
        let start = self.expect_kind(TokenKind::Define, "define")?;
        let first = self.parse_introduced_symbol()?;
        if self.looks_like_structure() {
            let (concept, parameters, body, end) = self.in_scope(|parser| {
                parser.install_fixities(Self::symbol_fixities(std::slice::from_ref(&first)))?;
                parser.expect_kind(TokenKind::Colon, ":")?;
                let concept = parser.expect_identifier()?.0;
                let parameters = parser.parse_parameters()?;
                parser.install_fixities(Self::symbol_fixities(&parameters))?;
                let (body, end) = parser.parse_statements_braced()?;
                Ok((concept, parameters, body, end))
            })?;
            self.install_fixities(Self::symbol_fixities(std::slice::from_ref(&first)))?;
            return Ok(self.node(
                span_between(&start.position, &end.position),
                Declaration::Structure {
                    symbol: first,
                    concept,
                    parameters,
                    body,
                },
            ));
        }

        let symbols = self.parse_remaining_symbols(first)?;
        let intro = self.parse_introduction(symbols, true, false, true)?;
        Ok(self.node(
            span_between(&start.position, &intro.end.position),
            Declaration::Define {
                symbols: intro.symbols,
                condition: intro.condition,
                label: intro.label,
                sources: intro.sources,
            },
        ))
    }

    fn looks_like_structure(&self) -> bool {
        if !matches!(self.current().content, TokenKind::Colon)
            || !matches!(self.kind_at(1), Some(TokenKind::Identifier(_)))
        {
            return false;
        }
        if matches!(self.kind_at(2), Some(TokenKind::LBrace)) {
            return true;
        }
        if !matches!(self.kind_at(2), Some(TokenKind::LBracket)) {
            return false;
        }
        let mut depth = 1usize;
        for (index, token) in self.tokens.iter().enumerate().skip(self.cursor + 3) {
            match token.content {
                TokenKind::LBracket => depth += 1,
                TokenKind::RBracket => {
                    depth -= 1;
                    if depth == 0 {
                        return matches!(
                            self.tokens.get(index + 1).map(|token| &token.content),
                            Some(TokenKind::LBrace)
                        );
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
        }
        false
    }

    fn parse_theorem(&mut self) -> Result<Node<Declaration>, ParseError> {
        let start = self.advance();
        let kind = match start.content {
            TokenKind::Theorem => TheoremKind::Theorem,
            TokenKind::Lemma => TheoremKind::Lemma,
            TokenKind::Corollary => TheoremKind::Corollary,
            _ => unreachable!("theorem parser called for a non-theorem token"),
        };
        let name = self.expect_identifier()?.0;
        let (signature, signature_end) = self.in_scope(Self::parse_statements_braced)?;
        let (proof, end) = if matches!(self.current().content, TokenKind::Proof)
            && matches!(self.kind_at(1), Some(TokenKind::LBrace))
        {
            self.advance();
            let (proof, end) = self.in_scope(Self::parse_statements_braced)?;
            (Some(proof), end)
        } else {
            (None, signature_end)
        };
        Ok(self.node(
            span_between(&start.position, &end.position),
            Declaration::Theorem {
                kind,
                name,
                signature,
                proof,
            },
        ))
    }

    fn parse_proof(&mut self) -> Result<Node<Declaration>, ParseError> {
        let start = self.expect_kind(TokenKind::Proof, "proof")?;
        let path = self.parse_path()?;
        let (body, end) = self.in_scope(Self::parse_statements_braced)?;
        Ok(self.node(
            span_between(&start.position, &end.position),
            Declaration::Proof { path, body },
        ))
    }

    fn parse_axiom(&mut self) -> Result<Node<Declaration>, ParseError> {
        let start = self.expect_kind(TokenKind::Axiom, "axiom")?;
        let declaration = match self.current().content {
            TokenKind::Define => self.parse_define()?,
            TokenKind::Theorem | TokenKind::Lemma | TokenKind::Corollary => self.parse_theorem()?,
            _ => return Err(self.unexpected("a definition or theorem after 'axiom'")),
        };
        Ok(self.node(
            span_from_token_to_span(&start.position, &declaration.span),
            Declaration::Axiom {
                declaration: Box::new(declaration),
            },
        ))
    }

    fn parse_parameters(&mut self) -> Result<Vec<Node<IntroducedSymbol>>, ParseError> {
        if !matches!(self.current().content, TokenKind::LBracket) {
            return Ok(Vec::new());
        }
        self.advance();
        let symbols = self.parse_symbols()?;
        self.expect_kind(TokenKind::RBracket, "]")?;
        Ok(symbols)
    }

    fn parse_statements_braced(&mut self) -> Result<(Vec<Node<Statement>>, Token), ParseError> {
        self.with_parse_depth(Self::parse_statements_braced_inner)
    }

    fn parse_statements_braced_inner(
        &mut self,
    ) -> Result<(Vec<Node<Statement>>, Token), ParseError> {
        self.expect_kind(TokenKind::LBrace, "{")?;
        let mut statements = Vec::new();
        while !matches!(self.current().content, TokenKind::RBrace | TokenKind::Eof) {
            statements.push(self.parse_statement()?);
        }
        let end = self.expect_kind(TokenKind::RBrace, "}")?;
        Ok((statements, end))
    }

    fn parse_statement(&mut self) -> Result<Node<Statement>, ParseError> {
        match self.current().content {
            TokenKind::Suppose => self.parse_suppose(),
            TokenKind::Fix | TokenKind::Let | TokenKind::LetBang => {
                let start = self.advance();
                let symbols = self.parse_symbols()?;
                let intro = self.parse_introduction(
                    symbols,
                    !matches!(start.content, TokenKind::Fix),
                    true,
                    true,
                )?;
                let kind = if matches!(start.content, TokenKind::Fix) {
                    Statement::Fix {
                        symbols: intro.symbols,
                        condition: intro.condition,
                        label: intro.label,
                        body: intro.body,
                    }
                } else {
                    Statement::Let {
                        symbols: intro.symbols,
                        condition: intro.condition,
                        unique: matches!(start.content, TokenKind::LetBang),
                        label: intro.label,
                        sources: intro.sources,
                        body: intro.body,
                    }
                };
                Ok(self.node(span_between(&start.position, &intro.end.position), kind))
            }
            TokenKind::Then => self.parse_then(),
            TokenKind::Sorry => {
                let start = self.advance();
                let end = self.expect_kind(TokenKind::Semi, ";")?;
                Ok(self.node(
                    span_between(&start.position, &end.position),
                    Statement::Sorry,
                ))
            }
            _ => Err(self.unexpected("a statement")),
        }
    }

    fn parse_suppose(&mut self) -> Result<Node<Statement>, ParseError> {
        let start = self.expect_kind(TokenKind::Suppose, "suppose")?;
        let proposition = self.parse_expression()?;
        let label = self.parse_label()?;
        let (body, end) = if matches!(self.current().content, TokenKind::LBrace) {
            let (body, end) = self.in_scope(Self::parse_statements_braced)?;
            (Some(body), end)
        } else {
            (None, self.expect_kind(TokenKind::Semi, ";")?)
        };
        Ok(self.node(
            span_between(&start.position, &end.position),
            Statement::Suppose {
                proposition,
                label,
                body,
            },
        ))
    }

    fn parse_then(&mut self) -> Result<Node<Statement>, ParseError> {
        let start = self.expect_kind(TokenKind::Then, "then")?;
        let proposition = self.parse_expression()?;
        let label = self.parse_label()?;
        let sources = self.parse_sources()?;
        let end = self.expect_kind(TokenKind::Semi, ";")?;
        Ok(self.node(
            span_between(&start.position, &end.position),
            Statement::Then {
                proposition,
                label,
                sources,
            },
        ))
    }

    fn parse_introduction(
        &mut self,
        symbols: Vec<Node<IntroducedSymbol>>,
        allow_sources: bool,
        allow_body: bool,
        install_flat: bool,
    ) -> Result<Introduction, ParseError> {
        // Introduced fixities are available in the condition and body. Only a
        // flat introduction can leave them active in the enclosing scope.
        let fixities = Self::symbol_fixities(&symbols);
        let intro = self.in_scope(|parser| {
            parser.install_fixities(fixities.clone())?;
            let mut condition = parser.parse_shared_condition(&symbols)?;
            if matches!(parser.current().content, TokenKind::With) {
                parser.advance();
                let with = parser.parse_expression()?;
                condition = Some(match condition {
                    Some(condition) => parser.conjoin(condition, with)?,
                    None => with,
                });
            }
            let condition = match condition {
                Some(condition) => condition,
                None => {
                    parser.expression_node(symbols[0].span.clone(), Expression::Boolean(true))?
                }
            };
            let label = parser.parse_label()?;
            let sources = if allow_sources {
                parser.parse_sources()?
            } else {
                Vec::new()
            };
            let (body, end) = if allow_body && matches!(parser.current().content, TokenKind::LBrace)
            {
                let (body, end) = parser.parse_statements_braced()?;
                (Some(body), end)
            } else {
                (None, parser.expect_kind(TokenKind::Semi, ";")?)
            };
            Ok(Introduction {
                symbols,
                condition,
                label,
                sources,
                body,
                end,
            })
        })?;
        if install_flat && intro.body.is_none() {
            self.install_fixities(fixities)?;
        }
        Ok(intro)
    }

    fn parse_shared_condition(
        &mut self,
        symbols: &[Node<IntroducedSymbol>],
    ) -> Result<Option<Node<Expression>>, ParseError> {
        let Some(operator) = self.current_operator() else {
            return Ok(None);
        };
        let fixity = match self.lookup_trailing_fixity(&operator) {
            Some(fixity) => fixity,
            None if self.lookup_prefix_fixity(&operator).is_some() => {
                return Err(self.operator_error(ParseErrorKind::InvalidOperatorUse(operator)));
            }
            None => return Err(self.operator_error(ParseErrorKind::MissingFixity(operator))),
        };
        let Fixity::Infix { associativity, .. } = fixity else {
            return Err(self.operator_error(ParseErrorKind::InvalidOperatorUse(operator)));
        };
        self.advance();
        let right = self.parse_expression()?;
        // Build references to each introduced symbol while retaining one RHS.
        let mut left = Vec::with_capacity(symbols.len());
        for symbol in symbols {
            let value = match &symbol.kind {
                IntroducedSymbol::Identifier(name) => {
                    self.expression_node(symbol.span.clone(), Expression::Identifier(name.clone()))?
                }
                IntroducedSymbol::Operator { operator, fixity } => {
                    let form = match fixity {
                        Fixity::Prefix { .. } => OperatorForm::Prefix,
                        Fixity::Infix { .. } => OperatorForm::Infix,
                        Fixity::Postfix { .. } => OperatorForm::Postfix,
                    };
                    self.expression_node(
                        symbol.span.clone(),
                        Expression::OperatorValue {
                            operator: operator.clone(),
                            form: Some(form),
                        },
                    )?
                }
            };
            left.push(value);
        }
        let span = span_between_spans(&left[0].span, &right.span);
        let kind = if left.len() == 1 {
            Expression::Infix {
                operator,
                associativity,
                left: Box::new(left.pop().expect("one introduced symbol")),
                right: Box::new(right),
            }
        } else {
            Expression::SharedInfix {
                operator,
                associativity,
                left,
                right: Box::new(right),
            }
        };
        Ok(Some(self.expression_node(span, kind)?))
    }

    fn parse_symbols(&mut self) -> Result<Vec<Node<IntroducedSymbol>>, ParseError> {
        let first = self.parse_introduced_symbol()?;
        self.parse_remaining_symbols(first)
    }

    fn parse_remaining_symbols(
        &mut self,
        first: Node<IntroducedSymbol>,
    ) -> Result<Vec<Node<IntroducedSymbol>>, ParseError> {
        let mut symbols = vec![first];
        while matches!(self.current().content, TokenKind::Comma) {
            self.advance();
            symbols.push(self.parse_introduced_symbol()?);
        }
        Ok(symbols)
    }

    fn parse_introduced_symbol(&mut self) -> Result<Node<IntroducedSymbol>, ParseError> {
        let start = self.current().position.clone();
        if let TokenKind::Identifier(name) = self.current().content.clone() {
            self.advance();
            return Ok(self.node(token_span(&start), IntroducedSymbol::Identifier(name)));
        }
        let fixity = if self.starts_fixity() {
            self.parse_fixity()?
        } else {
            Fixity::Infix {
                precedence: DEFAULT_PRECEDENCE,
                associativity: Associativity::Non,
            }
        };
        let (operator, end) = self.parse_introduced_operator()?;
        Ok(self.node(
            span_between(&start, &end.position),
            IntroducedSymbol::Operator { operator, fixity },
        ))
    }

    fn parse_introduced_operator(&mut self) -> Result<(String, Token), ParseError> {
        self.expect_kind(TokenKind::LParen, "'('")?;
        let operator = self
            .current_operator()
            .ok_or_else(|| self.unexpected("an operator"))?;
        if Self::builtin_fixity(&operator).is_some() {
            return Err(self.operator_error(ParseErrorKind::BuiltinOperatorRebinding(operator)));
        }
        self.advance();
        let end = self.expect_kind(TokenKind::RParen, "')'")?;
        Ok((operator, end))
    }

    fn parse_fixity(&mut self) -> Result<Fixity, ParseError> {
        let token = self.advance();
        let precedence = if let TokenKind::Number(value) = self.current().content.clone() {
            let number = self.advance();
            value
                .parse::<u16>()
                .ok()
                .filter(|value| (1..=199).contains(value))
                .ok_or(ParseError {
                    position: number.position,
                    kind: ParseErrorKind::InvalidPrecedence(value),
                })?
        } else {
            DEFAULT_PRECEDENCE
        };
        Ok(match token.content {
            TokenKind::Infix => Fixity::Infix {
                precedence,
                associativity: Associativity::Non,
            },
            TokenKind::Infixl => Fixity::Infix {
                precedence,
                associativity: Associativity::Left,
            },
            TokenKind::Infixr => Fixity::Infix {
                precedence,
                associativity: Associativity::Right,
            },
            TokenKind::Prefix => Fixity::Prefix { precedence },
            TokenKind::Postfix => Fixity::Postfix { precedence },
            _ => unreachable!("fixity parser called for a non-fixity token"),
        })
    }

    fn parse_label(&mut self) -> Result<Option<String>, ParseError> {
        if matches!(self.current().content, TokenKind::As) {
            self.advance();
            Ok(Some(self.expect_identifier()?.0))
        } else {
            Ok(None)
        }
    }

    fn parse_sources(&mut self) -> Result<Vec<Vec<String>>, ParseError> {
        if !matches!(self.current().content, TokenKind::By) {
            return Ok(Vec::new());
        }
        self.advance();
        let mut sources = vec![self.parse_path()?];
        while matches!(self.current().content, TokenKind::Comma) {
            self.advance();
            sources.push(self.parse_path()?);
        }
        Ok(sources)
    }

    fn parse_path(&mut self) -> Result<Vec<String>, ParseError> {
        let mut path = vec![self.expect_identifier()?.0];
        while matches!(self.current().content, TokenKind::Dot) {
            self.advance();
            path.push(self.expect_identifier()?.0);
        }
        Ok(path)
    }

    fn parse_expression(&mut self) -> Result<Node<Expression>, ParseError> {
        self.with_parse_depth(Self::parse_expression_inner)
    }

    fn parse_expression_inner(&mut self) -> Result<Node<Expression>, ParseError> {
        // Biconditional is non-associative; implication below is right-associative.
        let left = self.parse_implication()?;
        if !matches!(self.current().content, TokenKind::DoubleArrow) {
            return Ok(left);
        }
        self.advance();
        let right = self.parse_implication()?;
        if matches!(self.current().content, TokenKind::DoubleArrow) {
            return Err(self.operator_error(ParseErrorKind::InvalidOperatorUse("<=>".to_owned())));
        }
        self.expression_node(
            span_between_spans(&left.span, &right.span),
            Expression::Biconditional {
                left: Box::new(left),
                right: Box::new(right),
            },
        )
    }

    fn parse_implication(&mut self) -> Result<Node<Expression>, ParseError> {
        let left = self.parse_disjunction()?;
        if !matches!(self.current().content, TokenKind::FatArrow) {
            return Ok(left);
        }
        self.advance();
        let right = self.with_parse_depth(Self::parse_implication)?;
        self.expression_node(
            span_between_spans(&left.span, &right.span),
            Expression::Implication {
                left: Box::new(left),
                right: Box::new(right),
            },
        )
    }

    fn parse_disjunction(&mut self) -> Result<Node<Expression>, ParseError> {
        let mut left = self.parse_conjunction()?;
        while matches!(self.current().content, TokenKind::Or) {
            self.advance();
            let right = self.parse_conjunction()?;
            let span = span_between_spans(&left.span, &right.span);
            let depth = self.flattened_depth(&left, &right, matches!(left.kind, Expression::Or(_)));
            let mut values = match left.kind {
                Expression::Or(values) => values,
                _ => vec![left],
            };
            values.push(right);
            left = self.expression_node_with_depth(span, Expression::Or(values), depth)?;
        }
        Ok(left)
    }

    fn parse_conjunction(&mut self) -> Result<Node<Expression>, ParseError> {
        let mut left = self.parse_negation()?;
        while matches!(self.current().content, TokenKind::And) {
            self.advance();
            let right = self.parse_negation()?;
            left = self.conjoin(left, right)?;
        }
        Ok(left)
    }

    fn conjoin(
        &mut self,
        left: Node<Expression>,
        right: Node<Expression>,
    ) -> Result<Node<Expression>, ParseError> {
        let span = span_between_spans(&left.span, &right.span);
        let depth = self.flattened_depth(&left, &right, matches!(left.kind, Expression::And(_)));
        let mut values = match left.kind {
            Expression::And(values) => values,
            _ => vec![left],
        };
        values.push(right);
        self.expression_node_with_depth(span, Expression::And(values), depth)
    }

    fn parse_negation(&mut self) -> Result<Node<Expression>, ParseError> {
        match self.current().content {
            TokenKind::Not => {
                // Negation is represented as implication to false.
                let start = self.advance();
                let expression = self.with_parse_depth(Self::parse_negation)?;
                let span = span_from_token_to_span(&start.position, &expression.span);
                let falsehood =
                    self.expression_node(token_span(&start.position), Expression::Boolean(false))?;
                self.expression_node(
                    span,
                    Expression::Implication {
                        left: Box::new(expression),
                        right: Box::new(falsehood),
                    },
                )
            }
            TokenKind::Forall | TokenKind::Exists | TokenKind::ExistsBang => {
                self.parse_quantification()
            }
            TokenKind::Lambda => self.parse_lambda(),
            _ => self.parse_operator_expr(0, None),
        }
    }

    fn parse_quantification(&mut self) -> Result<Node<Expression>, ParseError> {
        let start = self.advance();
        let quantifier = match start.content {
            TokenKind::Forall => Quantifier::Forall,
            TokenKind::Exists => Quantifier::Exists,
            TokenKind::ExistsBang => Quantifier::ExistsUnique,
            _ => unreachable!("quantification parser called for another token"),
        };
        let symbols = self.parse_symbols()?;
        let (body, end) = self.in_scope(|parser| {
            parser.install_fixities(Self::symbol_fixities(&symbols))?;
            parser.parse_binder_body()
        })?;
        let span = span_from_token_to_span(&start.position, &end);
        // Unique existence keeps its binder group; other groups become nested
        // quantifiers sharing a span so resolution can preserve their scope.
        if quantifier == Quantifier::ExistsUnique {
            return self.expression_node(
                span,
                Expression::Quantified {
                    quantifier,
                    symbols,
                    body: Box::new(body),
                },
            );
        }
        let mut result = body;
        for symbol in symbols.into_iter().rev() {
            result = self.expression_node(
                span.clone(),
                Expression::Quantified {
                    quantifier,
                    symbols: vec![symbol],
                    body: Box::new(result),
                },
            )?;
        }
        Ok(result)
    }

    fn parse_lambda(&mut self) -> Result<Node<Expression>, ParseError> {
        let start = self.expect_kind(TokenKind::Lambda, "lambda")?;
        let parameter = self.expect_identifier()?.0;
        self.expect_kind(TokenKind::Colon, ":")?;
        // The domain can itself contain braces or dots, so distinguish the
        // braced body from the top-level dot form before parsing the body.
        let dot = self.find_lambda_dot(self.cursor, true);
        let domain = match dot {
            // Without a top-level brace, the braced interpretation cannot apply.
            Some(end) => self.parse_lambda_domain(end)?,
            None => {
                let checkpoint = (self.cursor, self.next_node_id);
                let braced_domain = self.parse_expression();
                match braced_domain {
                    Ok(domain) if matches!(self.current().content, TokenKind::LBrace) => domain,
                    Err(error) if error.kind == ParseErrorKind::NestingLimitExceeded => {
                        return Err(error);
                    }
                    result => {
                        let end = match self.find_lambda_dot(checkpoint.0, false) {
                            Some(end) => end,
                            None => {
                                return match result {
                                    Err(error) => Err(error),
                                    Ok(_) => Err(self.unexpected("'{' or '.'")),
                                };
                            }
                        };
                        self.cursor = checkpoint.0;
                        self.next_node_id = checkpoint.1;
                        self.parse_lambda_domain(end)?
                    }
                }
            }
        };
        let (body, end) = self.parse_binder_body()?;
        self.expression_node(
            span_from_token_to_span(&start.position, &end),
            Expression::Lambda {
                parameter,
                domain: Box::new(domain),
                body: Box::new(body),
            },
        )
    }

    fn parse_binder_body(&mut self) -> Result<(Node<Expression>, SourceSpan), ParseError> {
        match self.current().content {
            TokenKind::LBrace => {
                self.advance();
                let body = self.parse_expression()?;
                let end = self.expect_kind(TokenKind::RBrace, "}")?;
                Ok((body, token_span(&end.position)))
            }
            TokenKind::Dot => {
                self.advance();
                let body = self.parse_expression()?;
                let end = body.span.clone();
                Ok((body, end))
            }
            _ => Err(self.unexpected("'{' or '.'")),
        }
    }

    fn find_lambda_dot(&self, start: usize, require_no_outer_brace: bool) -> Option<usize> {
        let mut depth = 0usize;
        let mut dot = None;
        for (index, token) in self.tokens.iter().enumerate().skip(start) {
            match token.content {
                TokenKind::LBrace if depth == 0 && require_no_outer_brace => return None,
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace if depth > 0 => {
                    depth -= 1;
                }
                TokenKind::Dot if depth == 0 && dot.is_none() => {
                    if !require_no_outer_brace {
                        return Some(index);
                    }
                    dot = Some(index);
                }
                TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace
                | TokenKind::Comma
                | TokenKind::Semi
                | TokenKind::Pipe
                | TokenKind::Eof
                    if depth == 0 =>
                {
                    break;
                }
                _ => {}
            }
        }
        dot
    }

    fn parse_lambda_domain(&mut self, end: usize) -> Result<Node<Expression>, ParseError> {
        // Parse the domain as a bounded token slice, retaining fixities and node IDs.
        let mut tokens = self.tokens[self.cursor..end].to_vec();
        let mut position = self.tokens[end].position.clone();
        position.length = 0;
        tokens.push(Token {
            content: TokenKind::Eof,
            position,
        });
        let mut parser = Self {
            tokens,
            cursor: 0,
            scopes: self.scopes.clone(),
            next_node_id: self.next_node_id,
            parse_depth: self.parse_depth,
            expression_depths: std::mem::take(&mut self.expression_depths),
            imported_fixities: None,
            scanning_headers: false,
        };
        let result = parser.parse_expression_complete();
        self.expression_depths = parser.expression_depths;
        let domain = result?;
        self.cursor = end;
        self.next_node_id = parser.next_node_id;
        Ok(domain)
    }

    fn parse_operator_expr(
        &mut self,
        min_precedence: u16,
        enclosing_infix: Option<(u16, Associativity)>,
    ) -> Result<Node<Expression>, ParseError> {
        // Precedence climbing handles prefix, infix, and postfix forms; equal
        // precedence requires compatible associativity.
        let mut left = if let Some(operator) = self.current_operator() {
            match self.lookup_prefix_fixity(&operator) {
                Some(Fixity::Prefix { precedence }) => {
                    let start = self.advance();
                    let operand = self
                        .with_parse_depth(|parser| parser.parse_operator_expr(precedence, None))?;
                    self.expression_node(
                        span_from_token_to_span(&start.position, &operand.span),
                        Expression::Prefix {
                            operator,
                            operand: Box::new(operand),
                        },
                    )?
                }
                Some(_) => unreachable!("prefix slot contains a non-prefix fixity"),
                None if self.lookup_trailing_fixity(&operator).is_some() => {
                    return Err(self.operator_error(ParseErrorKind::InvalidOperatorUse(operator)));
                }
                None => {
                    return Err(self.operator_error(ParseErrorKind::MissingFixity(operator)));
                }
            }
        } else {
            self.parse_operator_operand()?
        };
        let mut previous_infix = None;
        while let Some(operator) = self.current_operator() {
            let fixity = match self.lookup_trailing_fixity(&operator) {
                Some(fixity) => fixity,
                None if self.lookup_prefix_fixity(&operator).is_some() => {
                    return Err(self.operator_error(ParseErrorKind::InvalidOperatorUse(operator)));
                }
                None => {
                    return Err(self.operator_error(ParseErrorKind::MissingFixity(operator)));
                }
            };
            match fixity {
                Fixity::Postfix { precedence } if precedence >= min_precedence => {
                    let end = self.advance();
                    left = self.expression_node(
                        span_from_span_to_token(&left.span, &end.position),
                        Expression::Postfix {
                            operator,
                            operand: Box::new(left),
                        },
                    )?;
                    previous_infix = None;
                }
                Fixity::Infix {
                    precedence,
                    associativity,
                } if precedence >= min_precedence => {
                    for previous in [previous_infix, enclosing_infix].into_iter().flatten() {
                        if previous.0 == precedence
                            && (previous.1 != associativity || associativity == Associativity::Non)
                        {
                            return Err(
                                self.operator_error(ParseErrorKind::InvalidOperatorUse(operator))
                            );
                        }
                    }
                    self.advance();
                    let right_minimum = match associativity {
                        Associativity::Left | Associativity::Non => precedence + 1,
                        Associativity::Right => precedence,
                    };
                    let enclosing = (associativity == Associativity::Right)
                        .then_some((precedence, associativity));
                    let right = self.with_parse_depth(|parser| {
                        parser.parse_operator_expr(right_minimum, enclosing)
                    })?;
                    left = self.expression_node(
                        span_between_spans(&left.span, &right.span),
                        Expression::Infix {
                            operator,
                            associativity,
                            left: Box::new(left),
                            right: Box::new(right),
                        },
                    )?;
                    previous_infix = Some((precedence, associativity));
                }
                Fixity::Postfix { .. } | Fixity::Infix { .. } => break,
                Fixity::Prefix { .. } => unreachable!("trailing slot contains a prefix fixity"),
            }
        }
        Ok(left)
    }

    fn parse_operator_operand(&mut self) -> Result<Node<Expression>, ParseError> {
        if matches!(self.current().content, TokenKind::LBrace) {
            return self.parse_set();
        }
        // Adjacent preatoms form juxtaposition; its operator is resolved later.
        let mut left = self.parse_preatom()?;
        while self.starts_atom() {
            let right = self.parse_preatom()?;
            left = self.expression_node(
                span_between_spans(&left.span, &right.span),
                Expression::Juxtaposition {
                    left: Box::new(left),
                    right: Box::new(right),
                },
            )?;
        }
        Ok(left)
    }

    fn parse_preatom(&mut self) -> Result<Node<Expression>, ParseError> {
        // Application and member suffixes bind before adjacent preatoms combine.
        let mut expression = self.parse_atom()?;
        loop {
            match self.current().content {
                TokenKind::LBracket => {
                    let opening = self.advance();
                    let mut arguments = self.parse_expressions(TokenKind::RBracket)?;
                    let end = self.expect_kind(TokenKind::RBracket, "]")?;
                    if arguments.len() > 1 {
                        let tuple = self.expression_node(
                            span_between(&opening.position, &end.position),
                            Expression::Tuple(arguments),
                        )?;
                        arguments = vec![tuple];
                    }
                    expression = self.expression_node(
                        span_from_span_to_token(&expression.span, &end.position),
                        Expression::Application {
                            function: Box::new(expression),
                            arguments,
                        },
                    )?;
                }
                TokenKind::Dot => {
                    self.advance();
                    let field = self.parse_atom()?;
                    expression = self.expression_node(
                        span_between_spans(&expression.span, &field.span),
                        Expression::Dot {
                            base: Box::new(expression),
                            field: Box::new(field),
                        },
                    )?;
                }
                _ => break,
            }
        }
        Ok(expression)
    }

    fn parse_atom(&mut self) -> Result<Node<Expression>, ParseError> {
        let token = self.advance();
        let span = token_span(&token.position);
        match token.content {
            TokenKind::Identifier(name) => self.expression_node(span, Expression::Identifier(name)),
            TokenKind::Number(number) => self.expression_node(span, Expression::Number(number)),
            TokenKind::String(value) => self.expression_node(span, Expression::String(value)),
            TokenKind::True => self.expression_node(span, Expression::Boolean(true)),
            TokenKind::False => self.expression_node(span, Expression::Boolean(false)),
            TokenKind::Set => self.expression_node(span, Expression::Identifier("Set".to_owned())),
            TokenKind::Prop => {
                self.expression_node(span, Expression::Identifier("Prop".to_owned()))
            }
            TokenKind::LParen => self.parse_parenthesized(token),
            found => Err(ParseError {
                position: token.position,
                kind: ParseErrorKind::UnexpectedToken {
                    expected: "an atom",
                    found,
                },
            }),
        }
    }

    fn parse_parenthesized(&mut self, opening: Token) -> Result<Node<Expression>, ParseError> {
        // A parenthesized operator is a value; form-less values are resolved later.
        let form = match self.current().content {
            TokenKind::Prefix => Some(OperatorForm::Prefix),
            TokenKind::Infix => Some(OperatorForm::Infix),
            TokenKind::Postfix => Some(OperatorForm::Postfix),
            _ => None,
        };
        if let Some(form) = form {
            self.advance();
            let operator = self
                .current_operator()
                .ok_or_else(|| self.unexpected("an operator"))?;
            self.advance();
            let end = self.expect_kind(TokenKind::RParen, ")")?;
            return self.expression_node(
                span_between(&opening.position, &end.position),
                Expression::OperatorValue {
                    operator,
                    form: Some(form),
                },
            );
        }
        if let Some(operator) = self.current_operator() {
            if matches!(self.kind_at(1), Some(TokenKind::RParen)) {
                self.advance();
                let end = self.advance();
                return self.expression_node(
                    span_between(&opening.position, &end.position),
                    Expression::OperatorValue {
                        operator,
                        form: None,
                    },
                );
            }
        }
        if matches!(self.current().content, TokenKind::RParen) {
            let end = self.advance();
            return self.expression_node(
                span_between(&opening.position, &end.position),
                Expression::Tuple(Vec::new()),
            );
        }
        let first = self.parse_expression()?;
        if !matches!(self.current().content, TokenKind::Comma) {
            let end = self.expect_kind(TokenKind::RParen, ")")?;
            let mut first = first;
            first.span = span_between(&opening.position, &end.position);
            return Ok(first);
        }
        let mut elements = vec![first];
        while matches!(self.current().content, TokenKind::Comma) {
            self.advance();
            if matches!(self.current().content, TokenKind::RParen) {
                break;
            }
            elements.push(self.parse_expression()?);
        }
        let end = self.expect_kind(TokenKind::RParen, ")")?;
        self.expression_node(
            span_between(&opening.position, &end.position),
            Expression::Tuple(elements),
        )
    }

    fn parse_set(&mut self) -> Result<Node<Expression>, ParseError> {
        let opening = self.expect_kind(TokenKind::LBrace, "{")?;
        if matches!(self.current().content, TokenKind::RBrace) {
            let end = self.advance();
            return self.expression_node(
                span_between(&opening.position, &end.position),
                Expression::Set(Vec::new()),
            );
        }
        if self.looks_like_set_builder() {
            let variable = self.expect_identifier()?.0;
            let domain = if matches!(self.current().content, TokenKind::Colon) {
                self.advance();
                Some(Box::new(self.parse_expression()?))
            } else {
                None
            };
            self.expect_kind(TokenKind::Pipe, "|")?;
            let predicate = self.parse_expression()?;
            let end = self.expect_kind(TokenKind::RBrace, "}")?;
            return self.expression_node(
                span_between(&opening.position, &end.position),
                Expression::SetBuilder {
                    variable,
                    domain,
                    predicate: Box::new(predicate),
                },
            );
        }
        self.parse_set_list(opening)
    }

    fn looks_like_set_builder(&self) -> bool {
        // A top-level pipe distinguishes a builder from an enumerated set.
        if !matches!(self.current().content, TokenKind::Identifier(_)) {
            return false;
        }
        match self.kind_at(1) {
            Some(TokenKind::Pipe) => return true,
            Some(TokenKind::Colon) => {}
            _ => return false,
        }
        let mut depth = 0usize;
        for token in &self.tokens[self.cursor + 2..] {
            match token.content {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace if depth > 0 => {
                    depth -= 1;
                }
                TokenKind::Pipe if depth == 0 => return true,
                TokenKind::RBrace | TokenKind::Eof if depth == 0 => return false,
                _ => {}
            }
        }
        false
    }

    fn parse_set_list(&mut self, opening: Token) -> Result<Node<Expression>, ParseError> {
        let values = self.parse_expressions(TokenKind::RBrace)?;
        let end = self.expect_kind(TokenKind::RBrace, "}")?;
        self.expression_node(
            span_between(&opening.position, &end.position),
            Expression::Set(values),
        )
    }

    fn parse_expressions(
        &mut self,
        closing: TokenKind,
    ) -> Result<Vec<Node<Expression>>, ParseError> {
        let mut values = vec![self.parse_expression()?];
        while matches!(self.current().content, TokenKind::Comma) {
            self.advance();
            if self.current().content == closing {
                break;
            }
            values.push(self.parse_expression()?);
        }
        Ok(values)
    }

    fn symbol_fixities(symbols: &[Node<IntroducedSymbol>]) -> Vec<OperatorFixity> {
        symbols
            .iter()
            .filter_map(|symbol| match &symbol.kind {
                IntroducedSymbol::Identifier(_) => None,
                IntroducedSymbol::Operator { operator, fixity } => {
                    Some((operator.clone(), *fixity, symbol.span.clone()))
                }
            })
            .collect()
    }

    fn install_fixities(&mut self, fixities: Vec<OperatorFixity>) -> Result<(), ParseError> {
        let scope = self.scopes.last_mut().expect("root scope exists");
        // Validate the entire batch before changing the scope.
        let mut pending: HashMap<String, OperatorFixities> = HashMap::new();
        for (operator, fixity, span) in fixities {
            let existing = scope.get(&operator).copied().unwrap_or_default();
            let candidate = pending.entry(operator.clone()).or_default();
            let (occupied, slot) = match fixity {
                Fixity::Prefix { .. } => (existing.prefix.is_some(), &mut candidate.prefix),
                Fixity::Infix { .. } | Fixity::Postfix { .. } => {
                    (existing.trailing.is_some(), &mut candidate.trailing)
                }
            };
            if occupied || slot.is_some() {
                return Err(ParseError {
                    position: token_position_from_span(&span),
                    kind: ParseErrorKind::DuplicateFixity(operator),
                });
            }
            *slot = Some(fixity);
        }
        for (operator, fixities) in pending {
            let existing = scope.entry(operator).or_default();
            if fixities.prefix.is_some() {
                existing.prefix = fixities.prefix;
            }
            if fixities.trailing.is_some() {
                existing.trailing = fixities.trailing;
            }
        }
        Ok(())
    }

    fn lookup_prefix_fixity(&self, operator: &str) -> Option<Fixity> {
        if Self::builtin_fixity(operator).is_some() {
            return None;
        }
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(operator).and_then(|fixities| fixities.prefix))
    }

    fn lookup_trailing_fixity(&self, operator: &str) -> Option<Fixity> {
        Self::builtin_fixity(operator).or_else(|| {
            self.scopes
                .iter()
                .rev()
                .find_map(|scope| scope.get(operator).and_then(|fixities| fixities.trailing))
        })
    }

    fn builtin_fixity(operator: &str) -> Option<Fixity> {
        match operator {
            "=" | "!=" | ":" | "!:" => Some(Fixity::Infix {
                precedence: COMPARISON_PRECEDENCE,
                associativity: Associativity::Non,
            }),
            "->" => Some(Fixity::Infix {
                precedence: ARROW_PRECEDENCE,
                associativity: Associativity::Right,
            }),
            _ => None,
        }
    }

    fn in_scope<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        self.scopes.push(HashMap::new());
        let result = parse(self);
        self.scopes.pop();
        result
    }

    fn current_operator(&self) -> Option<String> {
        match &self.current().content {
            TokenKind::Operator(operator) => Some(operator.clone()),
            TokenKind::Colon => Some(":".to_owned()),
            _ => None,
        }
    }

    fn starts_fixity(&self) -> bool {
        matches!(
            self.current().content,
            TokenKind::Infix
                | TokenKind::Infixl
                | TokenKind::Infixr
                | TokenKind::Prefix
                | TokenKind::Postfix
        )
    }

    fn starts_atom(&self) -> bool {
        matches!(
            self.current().content,
            TokenKind::Identifier(_)
                | TokenKind::Number(_)
                | TokenKind::String(_)
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Set
                | TokenKind::Prop
                | TokenKind::LParen
        )
    }

    fn expect_identifier(&mut self) -> Result<(String, Token), ParseError> {
        let token = self.advance();
        match token.content.clone() {
            TokenKind::Identifier(name) => Ok((name, token)),
            found => Err(ParseError {
                position: token.position,
                kind: ParseErrorKind::UnexpectedToken {
                    expected: "an identifier",
                    found,
                },
            }),
        }
    }

    fn expect_kind(
        &mut self,
        expected: TokenKind,
        name: &'static str,
    ) -> Result<Token, ParseError> {
        if std::mem::discriminant(&self.current().content) == std::mem::discriminant(&expected) {
            Ok(self.advance())
        } else {
            Err(self.unexpected(name))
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

    fn kind_at(&self, offset: usize) -> Option<&TokenKind> {
        self.tokens
            .get(self.cursor + offset)
            .map(|token| &token.content)
    }

    fn node<T>(&mut self, span: SourceSpan, kind: T) -> Node<T> {
        let id = NodeId(self.next_node_id);
        self.next_node_id = self.next_node_id.saturating_add(1);
        Node { id, span, kind }
    }

    fn expression_node(
        &mut self,
        span: SourceSpan,
        kind: Expression,
    ) -> Result<Node<Expression>, ParseError> {
        // Track structural depth separately from parser recursion so later
        // recursive consumers do not receive arbitrarily deep trees.
        let depth_of = |node: &Node<Expression>| {
            *self
                .expression_depths
                .get(&node.id)
                .expect("expression depth is recorded")
        };
        let children_depth = match &kind {
            Expression::Identifier(_)
            | Expression::Number(_)
            | Expression::String(_)
            | Expression::Boolean(_)
            | Expression::OperatorValue { .. } => 0,
            Expression::Application {
                function,
                arguments,
            } => arguments
                .iter()
                .map(depth_of)
                .fold(depth_of(function), usize::max),
            Expression::Dot { base, field }
            | Expression::Implication {
                left: base,
                right: field,
            }
            | Expression::Biconditional {
                left: base,
                right: field,
            }
            | Expression::Juxtaposition {
                left: base,
                right: field,
            }
            | Expression::Infix {
                left: base,
                right: field,
                ..
            } => depth_of(base).max(depth_of(field)),
            Expression::SharedInfix { left, right, .. } => {
                left.iter().map(depth_of).fold(depth_of(right), usize::max)
            }
            Expression::Tuple(elements)
            | Expression::Set(elements)
            | Expression::And(elements)
            | Expression::Or(elements) => elements.iter().map(depth_of).max().unwrap_or(0),
            Expression::SetBuilder {
                domain, predicate, ..
            } => domain
                .as_deref()
                .map(depth_of)
                .unwrap_or(0)
                .max(depth_of(predicate)),
            Expression::Lambda { domain, body, .. } => depth_of(domain).max(depth_of(body)),
            Expression::Quantified { body, .. } => depth_of(body),
            Expression::Prefix { operand, .. } | Expression::Postfix { operand, .. } => {
                depth_of(operand)
            }
        };
        self.expression_node_with_depth(span, kind, children_depth + 1)
    }

    fn flattened_depth(
        &self,
        left: &Node<Expression>,
        right: &Node<Expression>,
        already_flattened: bool,
    ) -> usize {
        let left_depth = self.expression_depths[&left.id] + usize::from(!already_flattened);
        left_depth.max(self.expression_depths[&right.id] + 1)
    }

    fn expression_node_with_depth(
        &mut self,
        span: SourceSpan,
        kind: Expression,
        depth: usize,
    ) -> Result<Node<Expression>, ParseError> {
        if depth > MAX_EXPRESSION_DEPTH {
            return Err(ParseError {
                position: token_position_from_span(&span),
                kind: ParseErrorKind::NestingLimitExceeded,
            });
        }
        let node = self.node(span, kind);
        self.expression_depths.insert(node.id, depth);
        Ok(node)
    }

    fn with_parse_depth<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        if self.parse_depth >= MAX_PARSE_DEPTH {
            return Err(self.operator_error(ParseErrorKind::NestingLimitExceeded));
        }
        self.parse_depth += 1;
        let result = parse(self);
        self.parse_depth -= 1;
        result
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

    fn operator_error(&self, kind: ParseErrorKind) -> ParseError {
        ParseError {
            position: self.current().position.clone(),
            kind,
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
    use super::*;
    use crate::syntax::lexer::Lexer;

    fn parser(source: &str) -> Parser {
        Parser::new(Lexer::lex(source, FileID(1)).unwrap())
    }

    fn file(source: &str) -> Node<AstFile> {
        parser(source).parse_file_complete().unwrap()
    }

    #[test]
    fn import_replaces_use_as_a_declaration_keyword() {
        file("import use; define use = 1;");
        assert!(parser("use algebra;").parse_file_complete().is_err());
        assert!(parser("define import = 1;").parse_file_complete().is_err());
    }

    #[test]
    fn operator_introductions_require_parentheses() {
        let source = "define infixl 60 (+); define G : Group[(*)] { then a * b; }";
        let parsed = file(source);
        let Declaration::Define { symbols, .. } = &parsed.kind.declarations[0].kind else {
            panic!("expected definition");
        };
        let span = &symbols[0].span;
        assert_eq!(
            &source[span.start_char as usize..span.end_char as usize],
            "infixl 60 (+)"
        );
        file("define (+); theorem t { then a + b; }");
        file("theorem t {} proof { fix infix 50 (`subset`); then a `subset` b; }");
        for source in [
            "define +;",
            "theorem t { fix infix +; }",
            "define G : Group[*] {}",
            "import algebra.(+) as infixl 50 +;",
        ] {
            assert!(parser(source).parse_file_complete().is_err(), "{source}");
        }
    }

    #[test]
    fn parses_declaration_forms_and_independent_proofs() {
        let source = r#"
            import algebra.groups as Groups;
            define G : Group[infixl 50 (*)] {
                then a * b = c;
            }
            define x, y : A with P[x, y] as fact by lib.first, second;
            theorem t { fix x; then x = x; }
            proof t { fix x; then x = x; }
            lemma l {} proof { sorry; }
            axiom corollary c {} proof { sorry; }
            axiom define w with P[w];
        "#;
        let file = file(source);
        assert_eq!(file.kind.declarations.len(), 8);
        assert!(matches!(
            &file.kind.declarations[0].kind,
            Declaration::Import { path, alias: Some(alias), .. }
                if path == &["algebra", "groups"] && alias == "Groups"
        ));
        assert!(matches!(
            &file.kind.declarations[1].kind,
            Declaration::Structure { concept, parameters, body, .. }
                if concept == "Group" && parameters.len() == 1 && body.len() == 1
        ));
        assert!(matches!(
            &file.kind.declarations[2].kind,
            Declaration::Define { symbols, label: Some(label), sources, .. }
                if symbols.len() == 2 && label == "fact"
                    && sources == &[vec!["lib", "first"], vec!["second"]]
        ));
        assert!(matches!(
            &file.kind.declarations[3].kind,
            Declaration::Theorem {
                kind: TheoremKind::Theorem,
                proof: None,
                ..
            }
        ));
        assert!(matches!(
            &file.kind.declarations[4].kind,
            Declaration::Proof { path, .. } if path == &["t"]
        ));
        assert!(matches!(
            &file.kind.declarations[5].kind,
            Declaration::Theorem {
                kind: TheoremKind::Lemma,
                proof: Some(_),
                ..
            }
        ));
        assert!(matches!(
            &file.kind.declarations[6].kind,
            Declaration::Axiom { declaration }
                if matches!(declaration.kind, Declaration::Theorem {
                    kind: TheoremKind::Corollary, proof: Some(_), ..
                })
        ));
        assert!(matches!(
            &file.kind.declarations[7].kind,
            Declaration::Axiom { declaration }
                if matches!(declaration.kind, Declaration::Define { .. })
        ));
    }

    #[test]
    fn operator_imports_use_supplied_or_overridden_fixities() {
        let source = "import algebra.(+); theorem t {} proof { then a + b; }";
        parser(source)
            .with_imported_fixities(HashMap::from([(
                0,
                vec![(
                    "+".to_owned(),
                    Fixity::Infix {
                        precedence: 50,
                        associativity: Associativity::Left,
                    },
                )],
            )]))
            .parse_file_complete()
            .unwrap();
        file("import algebra.(+) as infixl 50 (+); theorem t {} proof { then a + b; }");
        file(
            "import algebra.(prefix -) as prefix 70 (-); import algebra.(infix -) as infixl 50 (-); \
              theorem t {} proof { then -a - b; }",
        );
        file("import algebra.(+); theorem t {} proof { then algebra.(+); }");
        assert!(matches!(
            parser("import algebra.(+); theorem t {} proof { then a + b; }")
                .parse_file_complete()
                .unwrap_err()
                .kind,
            ParseErrorKind::MissingFixity(ref op) if op == "+"
        ));
        for source in [
            "import algebra.(+);",
            "import algebra.(+) as infixl 50 (+);",
        ] {
            assert!(matches!(
                parser(source)
                    .with_imported_fixities(HashMap::new())
                    .parse_file_complete()
                    .unwrap_err()
                    .kind,
                ParseErrorKind::MissingImportFixity(ref op) if op == "+"
            ));
        }
        assert!(
            parser("import algebra.(infixl 0 +);")
                .parse_file_complete()
                .is_err()
        );
        assert!(
            parser("import algebra.(infixl =);")
                .parse_file_complete()
                .is_err()
        );
        assert!(
            parser("import algebra.(+) as plus;")
                .parse_file_complete()
                .is_err()
        );
    }

    #[test]
    fn preserves_shared_conditions_and_uniqueness_for_elaboration() {
        let source = r#"
            theorem t {} proof {
                fix x, y : A with P[x, y] as h {
                    suppose P[x, y] as p { then P[x, y] by p; }
                }
                let! z : A with P[z] as unique by evidence.one, evidence.two;
                let u;
                let! v;
            }
        "#;
        let file = file(source);
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected attached proof");
        };
        let Statement::Fix {
            symbols,
            condition,
            label,
            body: Some(body),
        } = &proof[0].kind
        else {
            panic!("expected scoped fix");
        };
        assert_eq!(symbols.len(), 2);
        assert_eq!(label.as_deref(), Some("h"));
        let Expression::And(conditions) = &condition.kind else {
            panic!("expected combined condition");
        };
        assert_eq!(conditions.len(), 2);
        let Expression::SharedInfix {
            operator,
            left,
            right,
            ..
        } = &conditions[0].kind
        else {
            panic!("expected shared infix condition");
        };
        assert_eq!(operator, ":");
        assert!(matches!(&right.kind, Expression::Identifier(value) if value == "A"));
        for (value, name) in left.iter().zip(["x", "y"]) {
            assert!(matches!(
                &value.kind, Expression::Identifier(value) if value == name
            ));
        }
        assert!(matches!(
            &conditions[1].kind,
            Expression::Application { arguments, .. }
                if matches!(&arguments[0].kind, Expression::Tuple(values) if values.len() == 2)
        ));
        assert!(matches!(
            &body[0].kind,
            Statement::Suppose { label: Some(label), body: Some(_), .. } if label == "p"
        ));
        assert!(matches!(
            &proof[1].kind,
            Statement::Let { unique: true, condition: Node { kind: Expression::And(_), .. },
                label: Some(label), sources, body: None, .. }
                if label == "unique" && sources == &[vec!["evidence", "one"], vec!["evidence", "two"]]
        ));
        assert!(matches!(
            &proof[2].kind,
            Statement::Let {
                unique: false,
                condition: Node {
                    kind: Expression::Boolean(true),
                    ..
                },
                ..
            }
        ));
        assert!(matches!(
            &proof[3].kind,
            Statement::Let {
                unique: true,
                condition: Node {
                    kind: Expression::Boolean(true),
                    ..
                },
                ..
            }
        ));
        assert_ne!(left[0].id, left[1].id);
    }

    #[test]
    fn supports_infix_constraints_on_operator_symbols() {
        let file = file("theorem t {} proof { let infixl (+) : Operation with a + b = c; }");
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected proof");
        };
        assert!(matches!(
            &proof[0].kind,
            Statement::Let {
                condition: Node { kind: Expression::And(conditions), .. }, ..
            } if matches!(
                &conditions[0].kind,
                Expression::Infix { left, operator, .. }
                    if operator == ":" && matches!(
                        &left.kind,
                        Expression::OperatorValue { operator, form: Some(OperatorForm::Infix) }
                            if operator == "+"
                    )
            )
        ));
    }

    #[test]
    fn parses_quantified_operators_and_preserves_unique_groups() {
        let file = file(
            "theorem t {} proof { \
             then forall x, infixl (+) { x + x = x }; \
             then exists! x, y { x = y }; }",
        );
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected proof");
        };
        assert!(matches!(
            &proof[0].kind,
            Statement::Then {
                proposition: Node {
                    kind: Expression::Quantified {
                        quantifier: Quantifier::Forall, symbols, body
                    }, ..
                }, ..
            } if symbols.len() == 1 && matches!(
                &body.kind,
                Expression::Quantified { quantifier: Quantifier::Forall, symbols, .. }
                    if matches!(&symbols[0].kind, IntroducedSymbol::Operator { operator, .. } if operator == "+")
            )
        ));
        assert!(matches!(
            &proof[1].kind,
            Statement::Then {
                proposition: Node {
                    kind: Expression::Quantified {
                        quantifier: Quantifier::ExistsUnique, symbols, ..
                    }, ..
                }, ..
            } if symbols.len() == 2
        ));
        let error = parser("theorem t {} proof { then forall infix (+) { a + b }; then a + b; }")
            .parse_file_complete()
            .unwrap_err();
        assert!(matches!(error.kind, ParseErrorKind::MissingFixity(ref op) if op == "+"));
    }

    #[test]
    fn dot_quantifiers_extend_to_the_end_of_the_expression() {
        let expression = parser("forall x, y. P[x] => Q[y] and R")
            .parse_expression_complete()
            .unwrap();
        let Expression::Quantified {
            quantifier: Quantifier::Forall,
            body,
            ..
        } = expression.kind
        else {
            panic!("expected quantifier");
        };
        assert!(matches!(
            &body.kind,
            Expression::Quantified { body, .. }
                if matches!(&body.kind, Expression::Implication { right, .. }
                    if matches!(right.kind, Expression::And(_)))
        ));
        let expression = parser("(forall x. P[x]) and Q")
            .parse_expression_complete()
            .unwrap();
        assert!(matches!(expression.kind, Expression::And(_)));
        let expression = parser("exists! x, y. x = y")
            .parse_expression_complete()
            .unwrap();
        assert!(matches!(
            expression.kind,
            Expression::Quantified { quantifier: Quantifier::ExistsUnique, symbols, .. }
                if symbols.len() == 2
        ));
        file("theorem t {} proof { then forall infixl (+). a + b; }");
        let error = parser("theorem t {} proof { then forall infix (+). a + b; then a + b; }")
            .parse_file_complete()
            .unwrap_err();
        assert!(matches!(error.kind, ParseErrorKind::MissingFixity(ref op) if op == "+"));
    }

    #[test]
    fn dot_lambdas_use_first_top_level_dot_and_preserve_braced_domains() {
        let expression = parser("lambda x : A. f[x] => Q")
            .parse_expression_complete()
            .unwrap();
        assert!(matches!(
            expression.kind,
            Expression::Lambda { domain, body, .. }
                if matches!(domain.kind, Expression::Identifier(ref name) if name == "A")
                    && matches!(body.kind, Expression::Implication { .. })
        ));
        let expression = parser("lambda x : A. B.C")
            .parse_expression_complete()
            .unwrap();
        assert!(matches!(
            expression.kind,
            Expression::Lambda { domain, body, .. }
                if matches!(domain.kind, Expression::Identifier(ref name) if name == "A")
                    && matches!(body.kind, Expression::Dot { .. })
        ));
        for source in ["lambda x : (A.B). x", "lambda x : A.B { x }"] {
            let expression = parser(source).parse_expression_complete().unwrap();
            assert!(matches!(
                expression.kind,
                Expression::Lambda { domain, .. }
                    if matches!(domain.kind, Expression::Dot { .. })
            ));
        }
        let expression = parser("lambda x : A { x } and B.C")
            .parse_expression_complete()
            .unwrap();
        assert!(matches!(
            expression.kind,
            Expression::And(values)
                if matches!(values[0].kind, Expression::Lambda { .. })
                    && matches!(values[1].kind, Expression::Dot { .. })
        ));
        for source in [
            "lambda x : F[A.B]. x",
            "lambda x : {A.B}. x",
            "lambda x : A -> B. x",
            "lambda x : 1. 5",
            "lambda x : 1.5. x",
            "lambda x : A. {x}",
            "forall x. lambda y : A. f[x, y]",
            "f[lambda x : A. x, exists y. P[y]]",
        ] {
            parser(source)
                .parse_expression_complete()
                .unwrap_or_else(|error| panic!("{source}: {error:?}"));
        }
    }

    #[test]
    fn parses_deeply_nested_dot_lambdas() {
        let mut source = "x".to_owned();
        for _ in 0..24 {
            source = format!("lambda x : A. f[{source}]");
        }
        let mut expression = parser(&source).parse_expression_complete().unwrap();
        for _ in 0..24 {
            let Expression::Lambda { body, .. } = expression.kind else {
                panic!("expected lambda");
            };
            let Expression::Application { mut arguments, .. } = body.kind else {
                panic!("expected application");
            };
            assert_eq!(arguments.len(), 1);
            expression = arguments.pop().unwrap();
        }
        assert!(matches!(expression.kind, Expression::Identifier(ref name) if name == "x"));
    }

    #[test]
    fn dot_binders_reject_incomplete_or_invalid_domains_and_bodies() {
        for source in [
            "forall x.",
            "forall x P",
            "lambda x : . x",
            "lambda x : A.",
            "lambda x : A + B. x",
        ] {
            assert!(
                parser(source).parse_expression_complete().is_err(),
                "{source}"
            );
        }
        let error = parser("lambda x : A + B. x")
            .parse_expression_complete()
            .unwrap_err();
        assert!(matches!(error.kind, ParseErrorKind::MissingFixity(ref op) if op == "+"));
    }

    #[test]
    fn proofs_do_not_inherit_fixities_from_signatures_or_other_declarations() {
        for source in [
            "theorem t { fix infix (+); then a + b; } proof { then a + b; }",
            "theorem t { fix infix (+); then a + b; } proof t { then a + b; }",
            "define G : Group[infix (+)] {} theorem t {} proof { then a + b; }",
        ] {
            let error = parser(source).parse_file_complete().unwrap_err();
            assert!(
                matches!(error.kind, ParseErrorKind::MissingFixity(ref op) if op == "+"),
                "{source}: {error:?}"
            );
        }
        file(
            "theorem t { fix infix (+); then a + b; } \
             proof { fix infix (+); then a + b; } \
             proof t { fix infix (+); then a + b; }",
        );
    }

    #[test]
    fn top_level_operator_fixities_apply_to_later_declarations() {
        for prefix in ["", "axiom "] {
            let source = format!(
                "{prefix}define infixr 55 (^) : Set; \
                 theorem t {{ then a ^ b ^ c; }} proof {{ then a ^ b; }} \
                 proof t {{ then a ^ b; }}"
            );
            let parsed = file(&source);
            let Declaration::Theorem { signature, .. } = &parsed.kind.declarations[1].kind else {
                panic!("expected theorem");
            };
            let Statement::Then { proposition, .. } = &signature[0].kind else {
                panic!("expected conclusion");
            };
            assert!(matches!(
                &proposition.kind,
                Expression::Infix {
                    associativity: Associativity::Right,
                    right,
                    ..
                } if matches!(right.kind, Expression::Infix { .. })
            ));
        }

        let early = "theorem t { then a + b; } axiom define infixl (+) : Set;";
        assert!(matches!(
            parser(early).parse_file_complete().unwrap_err().kind,
            ParseErrorKind::MissingFixity(ref op) if op == "+"
        ));
    }

    #[test]
    fn top_level_structure_operator_does_not_export_parameter_fixities() {
        for prefix in ["", "axiom "] {
            let source = format!(
                "{prefix}define infixl 40 (~) : Group[infixl 70 (^)] \
                 {{ then a ~ b; then a ^ b; }} theorem t {{ then a ~ b; }}"
            );
            file(&source);
            let leaking = format!("{source} theorem u {{ then a ^ b; }}");
            assert!(matches!(
                parser(&leaking).parse_file_complete().unwrap_err().kind,
                ParseErrorKind::MissingFixity(ref op) if op == "^"
            ));
        }
    }

    #[test]
    fn top_level_fixities_shadow_and_conflict_by_scope() {
        let parsed = file(
            "axiom define infixl (+) : Set; \
             theorem t { fix infixr (+); then a + b + c; } \
             theorem u { then a + b + c; }",
        );
        let Declaration::Theorem {
            signature: inner, ..
        } = &parsed.kind.declarations[1].kind
        else {
            panic!("expected theorem");
        };
        let Declaration::Theorem {
            signature: outer, ..
        } = &parsed.kind.declarations[2].kind
        else {
            panic!("expected theorem");
        };
        assert!(matches!(
            &inner[1].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix {
                    associativity: Associativity::Right, right, ..
                }, .. }, ..
            } if matches!(right.kind, Expression::Infix { .. })
        ));
        assert!(matches!(
            &outer[0].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix {
                    associativity: Associativity::Left, left, ..
                }, .. }, ..
            } if matches!(left.kind, Expression::Infix { .. })
        ));
        for source in [
            "axiom define infixl (+) : Set; define infixr (+) : Set;",
            "axiom define infixl (+) : Set; define postfix (+) : Set;",
            "import algebra.(+) as infixl 50 (+); define infixl (+) : Set;",
            "define infixl (+) : Set; import algebra.(+) as infixl 50 (+);",
        ] {
            assert!(matches!(
                parser(source).parse_file_complete().unwrap_err().kind,
                ParseErrorKind::DuplicateFixity(ref op) if op == "+"
            ));
        }
    }

    #[test]
    fn introduced_fixities_are_scoped_and_available_in_conditions() {
        file(
            "theorem t {} proof { \
             fix infixl (*) with a * b = c; \
             fix infixr (*) { then a * b * c = d; } \
             then a * b * c = d; }",
        );
        for source in [
            "theorem t {} proof { fix infix (*) {} then a * b; }",
            "theorem t {} proof { suppose true { let infix (*); } then a * b; }",
        ] {
            let error = parser(source).parse_file_complete().unwrap_err();
            assert!(matches!(error.kind, ParseErrorKind::MissingFixity(ref op) if op == "*"));
        }
        let error = parser("theorem t {} proof { fix infix (*); let postfix (*); }")
            .parse_file_complete()
            .unwrap_err();
        assert!(matches!(error.kind, ParseErrorKind::DuplicateFixity(ref op) if op == "*"));
        let mut parser = parser("theorem t {} proof { fix infix (*) with a * ; }");
        assert!(parser.parse_file_complete().is_err());
        assert!(parser.lookup_prefix_fixity("*").is_none());
        assert!(parser.lookup_trailing_fixity("*").is_none());
    }

    #[test]
    fn supports_prefix_and_infix_forms_of_one_operator() {
        let file = file(
            "theorem t {} proof { \
             fix prefix 70 (-), infixl 50 (-); \
             then -a - b; then a - -b; \
             fix infixr 50 (-) { then -a - b - c; } \
             then a - b - c; }",
        );
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected proof");
        };
        assert!(matches!(
            &proof[1].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix { left, operator, .. }, .. },
                ..
            } if operator == "-" && matches!(&left.kind, Expression::Prefix { operator, .. } if operator == "-")
        ));
        assert!(matches!(
            &proof[2].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix { right, .. }, .. }, ..
            } if matches!(&right.kind, Expression::Prefix { operator, .. } if operator == "-")
        ));
        assert!(matches!(
            &proof[3].kind,
            Statement::Fix { body: Some(body), .. }
                if matches!(
                    &body[0].kind,
                    Statement::Then {
                        proposition: Node {
                            kind: Expression::Infix { associativity: Associativity::Right, left, right, .. },
                            ..
                        }, ..
                    } if matches!(&left.kind, Expression::Prefix { .. })
                        && matches!(&right.kind, Expression::Infix { associativity: Associativity::Right, .. })
                )
        ));
        assert!(matches!(
            &proof[4].kind,
            Statement::Then {
                proposition: Node {
                    kind: Expression::Infix { associativity: Associativity::Left, left, .. }, ..
                }, ..
            } if matches!(&left.kind, Expression::Infix { associativity: Associativity::Left, .. })
        ));
        parser("theorem t {} proof { then forall prefix (-), infixl (-). -a - b; }")
            .parse_file_complete()
            .unwrap();
    }

    #[test]
    fn scoped_trailing_fixities_shadow_without_affecting_prefix() {
        file(
            "theorem t {} proof { \
             fix prefix 70 (!), infixl 50 (!); \
             fix postfix 80 (!) { then !a !; } \
             then !a ! b; }",
        );
        file(
            "theorem t {} proof { \
             fix prefix 70 (!), postfix 80 (!); \
             fix infixl 50 (!) { then !a ! b; } \
             then !a !; }",
        );
    }

    #[test]
    fn rejects_conflicting_trailing_fixities_and_duplicate_forms() {
        for source in [
            "theorem t {} proof { fix infix (!), postfix (!); }",
            "theorem t {} proof { fix postfix (!); fix infix (!); }",
            "theorem t {} proof { fix prefix (!), prefix (!); }",
            "theorem t {} proof { fix infixl (!); fix infixr (!); }",
        ] {
            assert!(
                matches!(
                    parser(source).parse_file_complete().unwrap_err().kind,
                    ParseErrorKind::DuplicateFixity(ref op) if op == "!"
                ),
                "{source}"
            );
        }
        let mut parser = parser("!");
        let span = token_span(&parser.current().position);
        assert!(
            parser
                .install_fixities(vec![
                    (
                        "!".to_owned(),
                        Fixity::Prefix { precedence: 70 },
                        span.clone()
                    ),
                    (
                        "!".to_owned(),
                        Fixity::Postfix { precedence: 80 },
                        span.clone()
                    ),
                    (
                        "!".to_owned(),
                        Fixity::Infix {
                            precedence: 50,
                            associativity: Associativity::Left,
                        },
                        span
                    ),
                ])
                .is_err()
        );
        assert!(parser.lookup_prefix_fixity("!").is_none());
        assert!(parser.lookup_trailing_fixity("!").is_none());
    }

    #[test]
    fn preserves_qualified_operator_values_and_binding_forms() {
        for (source, expected) in [
            ("(prefix -)", Some(OperatorForm::Prefix)),
            ("(infix -)", Some(OperatorForm::Infix)),
            ("(postfix -)", Some(OperatorForm::Postfix)),
            ("(-)", None),
        ] {
            let expression = parser(source).parse_expression_complete().unwrap();
            assert!(matches!(
                expression.kind,
                Expression::OperatorValue { ref operator, form }
                    if operator == "-" && form == expected
            ));
        }
        file(
            "theorem t {} proof { fix prefix (-), infixl (-) : Operation; \
             then f[(prefix -), (infix -)]; then g.(postfix -); }",
        );
        let file = file("theorem t {} proof { fix prefix (-), infixl (-) : Operation; }");
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected proof");
        };
        let Statement::Fix { condition, .. } = &proof[0].kind else {
            panic!("expected introduction");
        };
        let Expression::SharedInfix { left, .. } = &condition.kind else {
            panic!("expected shared condition");
        };
        for (value, expected) in left.iter().zip([OperatorForm::Prefix, OperatorForm::Infix]) {
            assert!(matches!(
                &value.kind,
                Expression::OperatorValue { operator, form: Some(form) }
                    if operator == "-" && *form == expected
            ));
        }
        for source in ["(prefix)", "(infix 50 -)", "(infixl -)", "f[prefix (-)]"] {
            assert!(
                parser(source).parse_expression_complete().is_err(),
                "{source}"
            );
        }
    }

    #[test]
    fn rejects_typed_parameters_and_fixity_introductions_in_applications() {
        for source in [
            "define G : Group[x : A] {}",
            "theorem t {} proof { then f[infix (+)]; }",
            "theorem t {} proof { then f[+]; }",
            "theorem t {} proof { then f[]; }",
        ] {
            assert!(parser(source).parse_file_complete().is_err(), "{source}");
        }
        file("theorem t {} proof { then f[(+)]; }");
    }

    #[test]
    fn validates_fixity_precedence_in_all_introduction_positions() {
        file("define G : Group[infixl 1 (+), postfix 199 (!)] {}");
        for source in [
            "define G : Group[infix 0 (+)] {}",
            "define G : Group[infix 200 (+)] {}",
            "theorem t {} proof { fix prefix 2.5 (!); }",
        ] {
            assert!(
                matches!(
                    parser(source).parse_file_complete().unwrap_err().kind,
                    ParseErrorKind::InvalidPrecedence(_)
                ),
                "{source}"
            );
        }
    }

    #[test]
    fn generic_operator_tokens_keep_builtin_fixities() {
        for operator in ["=", "!=", ":", "!:"] {
            let source = format!("a {operator} b {operator} c");
            assert!(
                matches!(
                    parser(&source)
                        .parse_expression_complete()
                        .unwrap_err()
                        .kind,
                    ParseErrorKind::InvalidOperatorUse(_)
                ),
                "{source}"
            );
        }
        let expression = parser("A -> B -> C").parse_expression_complete().unwrap();
        assert!(matches!(
            expression.kind,
            Expression::Infix { operator, right, .. }
                if operator == "->"
                    && matches!(&right.kind, Expression::Infix { operator, .. } if operator == "->")
        ));
        assert!(parser("a := b").parse_expression_complete().is_err());
        assert!(matches!(
            parser("theorem t {} proof { fix infix (:=); }")
                .parse_file_complete()
                .unwrap_err()
                .kind,
            ParseErrorKind::UnexpectedToken {
                found: TokenKind::ColonEq,
                ..
            }
        ));
    }

    #[test]
    fn builtins_have_mathematical_precedence() {
        let file = file(
            "theorem t {} proof { \
             fix infixl (*); \
             then a * b = c; \
             then f : A -> B; \
             then a * b = c * d; }",
        );
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected proof");
        };
        assert!(matches!(
            &proof[1].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix { operator, left, .. }, .. },
                ..
            } if operator == "="
                && matches!(&left.kind, Expression::Infix { operator, .. } if operator == "*")
        ));
        assert!(matches!(
            &proof[2].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix { operator, right, .. }, .. },
                ..
            } if operator == ":"
                && matches!(&right.kind, Expression::Infix { operator, .. } if operator == "->")
        ));
        assert!(matches!(
            &proof[3].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix { operator, left, right, .. }, .. },
                ..
            } if operator == "="
                && matches!(&left.kind, Expression::Infix { operator, .. } if operator == "*")
                && matches!(&right.kind, Expression::Infix { operator, .. } if operator == "*")
        ));
        assert!(matches!(
            parser("a = b : A")
                .parse_expression_complete()
                .unwrap_err()
                .kind,
            ParseErrorKind::InvalidOperatorUse(_)
        ));
        let weak = parser("theorem t {} proof { fix infixl 10 (+); then a + b = c; }")
            .parse_file_complete()
            .unwrap();
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &weak.kind.declarations[0].kind
        else {
            panic!("expected proof");
        };
        assert!(matches!(
            &proof[1].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix { operator, right, .. }, .. },
                ..
            } if operator == "+"
                && matches!(&right.kind, Expression::Infix { operator, .. } if operator == "=")
        ));
    }

    #[test]
    fn builtins_cannot_be_rebound_but_remain_operator_values() {
        for operator in ["=", "!=", ":", "!:", "->"] {
            for form in ["", "prefix ", "infixl 60 ", "postfix "] {
                let source = format!("theorem t {{}} proof {{ fix {form}({operator}); }}");
                assert!(
                    matches!(
                        parser(&source).parse_file_complete().unwrap_err().kind,
                        ParseErrorKind::BuiltinOperatorRebinding(ref op) if op == operator
                    ),
                    "{source}"
                );
            }
            let source =
                format!("theorem t {{}} proof {{ then f[({operator}), (infix {operator})]; }}");
            file(&source);
        }
        for source in [
            "define infixl (=);",
            "define G : Group[infixl (=)] {}",
            "theorem t {} proof { suppose true { let infixl (=); } }",
            "theorem t {} proof { then forall infixl (=). P; }",
        ] {
            assert!(
                matches!(
                    parser(source).parse_file_complete().unwrap_err().kind,
                    ParseErrorKind::BuiltinOperatorRebinding(ref op) if op == "="
                ),
                "{source}"
            );
        }
    }

    #[test]
    fn double_colon_is_a_normal_custom_operator() {
        let error = parser("a :: b").parse_expression_complete().unwrap_err();
        assert!(matches!(error.kind, ParseErrorKind::MissingFixity(ref op) if op == "::"));
        let file = file("theorem t {} proof { fix infixl (::); then a :: b :: c; then f[(::)]; }");
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected proof");
        };
        assert!(matches!(
            &proof[1].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix { operator, left, .. }, .. },
                ..
            } if operator == "::"
                && matches!(&left.kind, Expression::Infix { operator, .. } if operator == "::")
        ));
    }

    #[test]
    fn checks_operator_precedence_and_equal_precedence_associativity() {
        let file = file(
            "theorem t {} proof { \
             let infixl 50 (+), infixl 60 (*); \
             then a + b * c + d; \
             let infixr 40 (^); then a ^ b ^ c; }",
        );
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected proof");
        };
        assert!(matches!(
            &proof[1].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix { operator, left, .. }, .. }, ..
            } if operator == "+" && matches!(
                &left.kind, Expression::Infix { operator, right, .. }
                    if operator == "+" && matches!(&right.kind, Expression::Infix { operator, .. } if operator == "*")
            )
        ));
        assert!(matches!(
            &proof[3].kind,
            Statement::Then {
                proposition: Node { kind: Expression::Infix { operator, right, .. }, .. }, ..
            } if operator == "^" && matches!(&right.kind, Expression::Infix { operator, .. } if operator == "^")
        ));
        for source in [
            "theorem t {} proof { let infixl 50 (+), infixr 50 (^); then a + b ^ c; }",
            "theorem t {} proof { let infixl 50 (+), infixr 50 (^); then a ^ b + c; }",
            "theorem t {} proof { let infix 50 (~~), infixr 50 (^); then a ^ b ~~ c; }",
            "theorem t {} proof { then a = b = c; }",
        ] {
            assert!(
                matches!(
                    parser(source).parse_file_complete().unwrap_err().kind,
                    ParseErrorKind::InvalidOperatorUse(_)
                ),
                "{source}"
            );
        }
        parser("theorem t {} proof { let infixl 50 (+), infixr 50 (^); then a + (b ^ c); }")
            .parse_file_complete()
            .unwrap();
    }

    #[test]
    fn parses_postfix_prefix_and_rejects_postfix_juxtaposition() {
        file(
            "theorem t {} proof { let prefix 70 (~), postfix 80 (!), infixl 50 (+); \
             then ~a ! + 5; then (a !) b; }",
        );
        assert!(
            parser("theorem t {} proof { let postfix (!); then a ! b; }")
                .parse_file_complete()
                .is_err()
        );
    }

    #[test]
    fn preserves_biconditional_and_desugars_negation() {
        let expression = parser("(forall x { P[x] }) <=> not Q")
            .parse_expression_complete()
            .unwrap();
        let Expression::Biconditional { left, right } = &expression.kind else {
            panic!("expected biconditional");
        };
        assert!(matches!(left.kind, Expression::Quantified { .. }));
        assert!(matches!(
            &right.kind,
            Expression::Implication { right, .. }
                if matches!(right.kind, Expression::Boolean(false))
        ));
        assert!(matches!(
            parser("P => Q <=> R => S")
                .parse_expression_complete()
                .unwrap()
                .kind,
            Expression::Biconditional { left, right }
                if matches!(left.kind, Expression::Implication { .. })
                    && matches!(right.kind, Expression::Implication { .. })
        ));
        assert!(parser("P <=> Q <=> R").parse_expression_complete().is_err());
    }

    #[test]
    fn nested_biconditionals_have_linear_ast_size() {
        let mut source = "P".to_owned();
        for _ in 0..12 {
            source = format!("({source} <=> P)");
        }
        let mut expression = parser(&source).parse_expression_complete().unwrap();
        let mut nodes = 0;
        while let Expression::Biconditional { left, right } = expression.kind {
            assert!(matches!(right.kind, Expression::Identifier(ref name) if name == "P"));
            nodes += 2;
            expression = *left;
        }
        assert!(matches!(expression.kind, Expression::Identifier(ref name) if name == "P"));
        assert_eq!(nodes + 1, 25);
    }

    #[test]
    fn shared_conditions_keep_one_rhs_and_grow_linearly() {
        let names = (0..100)
            .map(|i| format!("x{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let rhs = vec!["P"; 100].join(" and ");
        let file = file(&format!(
            "theorem t {{}} proof {{ fix {names} : ({rhs}); }}"
        ));
        let Declaration::Theorem {
            proof: Some(proof), ..
        } = &file.kind.declarations[0].kind
        else {
            panic!("expected proof");
        };
        let Statement::Fix { condition, .. } = &proof[0].kind else {
            panic!("expected fix");
        };
        let Expression::SharedInfix { left, right, .. } = &condition.kind else {
            panic!("expected shared infix condition");
        };
        assert_eq!(left.len(), 100);
        assert!(matches!(
            &right.kind, Expression::And(parts) if parts.len() == 100
        ));
    }

    #[test]
    fn excessive_nesting_returns_an_error_on_a_normal_thread_stack() {
        std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(|| {
                let expressions = [
                    format!("{}P{}", "(".repeat(200), ")".repeat(200)),
                    format!("{}P", "not ".repeat(200)),
                    format!("{}P", "P => ".repeat(200)),
                    format!("{}A", "A -> ".repeat(200)),
                    "x ".repeat(200),
                    format!("x{}", ".x".repeat(200)),
                    format!("{}x{}{}", "(".repeat(54), ".x".repeat(200), ")".repeat(54)),
                    format!(
                        "forall {}. P",
                        (0..200)
                            .map(|i| format!("x{i}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    format!("{}x{}", "lambda x : A. f[".repeat(100), "]".repeat(100)),
                ];
                for source in expressions {
                    let mut parser = parser(&source);
                    assert_eq!(
                        parser.parse_expression_complete().unwrap_err().kind,
                        ParseErrorKind::NestingLimitExceeded
                    );
                    assert_eq!(parser.parse_depth, 0);
                }
                for source in [
                    format!(
                        "theorem t {{}} proof {{ {}then P; {} }}",
                        "suppose P { ".repeat(100),
                        "}".repeat(100)
                    ),
                    format!(
                        "theorem t {{}} proof {{ fix infixl (+); then {}x; }}",
                        "x + ".repeat(200)
                    ),
                ] {
                    let mut parser = parser(&source);
                    assert_eq!(
                        parser.parse_file_complete().unwrap_err().kind,
                        ParseErrorKind::NestingLimitExceeded
                    );
                    assert_eq!(parser.parse_depth, 0);
                }
                parser(&format!("{}P{}", "(".repeat(55), ")".repeat(55)))
                    .parse_expression_complete()
                    .unwrap();
                assert_eq!(
                    parser(&format!("{}P{}", "(".repeat(56), ")".repeat(56)))
                        .parse_expression_complete()
                        .unwrap_err()
                        .kind,
                    ParseErrorKind::NestingLimitExceeded
                );
                parser(&format!("x{}", ".x".repeat(127)))
                    .parse_expression_complete()
                    .unwrap();
                assert_eq!(
                    parser(&format!("x{}", ".x".repeat(128)))
                        .parse_expression_complete()
                        .unwrap_err()
                        .kind,
                    ParseErrorKind::NestingLimitExceeded
                );
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn parses_sets_lambdas_tuples_and_full_expression_arguments() {
        for source in [
            "{}",
            "{a, b,}",
            "{x | P[x]}",
            "{x : A | P[x]}",
            "{x : {a, b} | P[x]}",
            "{x : A}",
            "(x,)",
            "(x, y,)",
            "f[x = y, lambda z : A { z },]",
            "lambda x : {A} { x }",
            "a + {b}",
        ] {
            let mut parser = parser(source);
            if source == "a + {b}" {
                parser.scopes.last_mut().unwrap().insert(
                    "+".to_owned(),
                    OperatorFixities {
                        prefix: None,
                        trailing: Some(Fixity::Infix {
                            precedence: 50,
                            associativity: Associativity::Left,
                        }),
                    },
                );
            }
            parser.parse_expression_complete().unwrap_or_else(|error| {
                panic!("{source}: {error:?}");
            });
        }
        assert!(matches!(
            parser("{x : A | P[x]}")
                .parse_expression_complete()
                .unwrap()
                .kind,
            Expression::SetBuilder {
                domain: Some(_),
                ..
            }
        ));
        assert!(matches!(
            parser("{x : A}").parse_expression_complete().unwrap().kind,
            Expression::Set(_)
        ));
        let error = parser("{x : A + B | P[x]}")
            .parse_expression_complete()
            .unwrap_err();
        assert!(matches!(error.kind, ParseErrorKind::MissingFixity(ref op) if op == "+"));
        assert!(parser("a {b}").parse_expression_complete().is_err());
        assert!(
            parser("lambda x { x }")
                .parse_expression_complete()
                .is_err()
        );
    }

    #[test]
    fn checks_application_and_member_suffixes_and_tuple_desugaring() {
        let expression = parser("a.b[x, y].(+)").parse_expression_complete().unwrap();
        let Expression::Dot { base, field } = expression.kind else {
            panic!("expected final field access");
        };
        assert!(matches!(
            field.kind,
            Expression::OperatorValue { ref operator, form: None } if operator == "+"
        ));
        let Expression::Application {
            function,
            arguments,
        } = base.kind
        else {
            panic!("expected application");
        };
        assert!(matches!(function.kind, Expression::Dot { .. }));
        assert!(matches!(&arguments[0].kind, Expression::Tuple(values) if values.len() == 2));
    }
}
