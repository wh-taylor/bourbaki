use std::collections::{HashMap, HashSet};

use crate::syntax::{
    ast::{Associativity, Fixity, LetBinding, Node, NodeId, SourceSpan, Term},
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
            next_node_id: 0,
        }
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
                arguments.push(self.parse_term()?);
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

            if JUXTAPOSITION_PRECEDENCE >= min_precedence && self.starts_atom() {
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
        matches!(
            self.current().content,
            TokenKind::Infix
                | TokenKind::Infixl
                | TokenKind::Infixr
                | TokenKind::Prefix
                | TokenKind::Postfix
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

#[cfg(test)]
mod tests {
    use crate::syntax::{lexer::Lexer, token::FileID};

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
}
