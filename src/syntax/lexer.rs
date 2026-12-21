//! Convert source text into tokens with character-based source positions.
//!
//! The lexer recognizes keywords, literals, delimiters, and operator spellings;
//! operator fixity and meaning are determined by later stages.

use crate::syntax::token::{FileID, Token, TokenKind, TokenPosition};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub position: TokenPosition,
    pub kind: LexErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LexErrorKind {
    UnexpectedCharacter(char),
    InvalidEscape(char),
    InvalidQuotedOperator,
    SourceTooLarge,
    UnterminatedQuotedOperator,
    UnterminatedString,
}

// Leave room for one-based line and column positions in u32.
const MAX_SOURCE_CHARS: usize = (u32::MAX - 1) as usize;

pub struct Lexer {
    // Index and lengths count Unicode scalar values, not UTF-8 bytes.
    chars: Vec<char>,
    index: u32,
    line: u32,
    column: u32,
    file_id: FileID,
}

impl Lexer {
    pub fn new(source: &str, file_id: FileID) -> Result<Self, LexError> {
        if source.len() > MAX_SOURCE_CHARS && source.chars().count() > MAX_SOURCE_CHARS {
            return Err(LexError {
                position: TokenPosition {
                    file_id,
                    index: 0,
                    column: 1,
                    line: 1,
                    length: 0,
                },
                kind: LexErrorKind::SourceTooLarge,
            });
        }

        Ok(Self {
            chars: source.chars().collect(),
            index: 0,
            line: 1,
            column: 1,
            file_id,
        })
    }

    pub fn lex(source: &str, file_id: FileID) -> Result<Vec<Token>, LexError> {
        let mut lexer = Self::new(source, file_id)?;
        let mut tokens = Vec::new();

        loop {
            let token = lexer.next_token()?;
            let is_eof = matches!(token.content, TokenKind::Eof);
            tokens.push(token);
            if is_eof {
                break;
            }
        }

        Ok(tokens)
    }

    pub fn tokenize(source: &str, file_id: FileID) -> Result<Vec<Token>, LexError> {
        Self::lex(source, file_id)
    }

    pub fn lex_with_file_id(source: &str, file_id: u32) -> Result<Vec<Token>, LexError> {
        Self::lex(source, FileID(file_id))
    }

    pub fn next_token(&mut self) -> Result<Token, LexError> {
        self.skip_ignored();

        let start_index = self.index;
        let start_column = self.column;
        let start_line = self.line;

        let Some(ch) = self.peek(0) else {
            return Ok(self.token(TokenKind::Eof, start_index, start_column, start_line, 0));
        };

        // Recognize the compound keywords before splitting identifiers from operators.
        let bang_keyword = if self.starts_with("exists!") {
            Some(("exists!", TokenKind::ExistsBang))
        } else if self.starts_with("let!") {
            Some(("let!", TokenKind::LetBang))
        } else {
            None
        };
        if let Some((spelling, kind)) = bang_keyword {
            for _ in spelling.chars() {
                self.advance();
            }
            let length = self.index - start_index;
            return Ok(self.token(kind, start_index, start_column, start_line, length));
        }

        if ch == '"' {
            return self.lex_string();
        }

        if ch == '`' {
            return self.lex_quoted_operator();
        }

        if ch.is_alphabetic() || ch == '_' {
            return Ok(self.lex_identifier());
        }

        if ch.is_ascii_digit() {
            return Ok(self.lex_number());
        }

        let delimiter = match ch {
            '(' => Some(TokenKind::LParen),
            ')' => Some(TokenKind::RParen),
            '[' => Some(TokenKind::LBracket),
            ']' => Some(TokenKind::RBracket),
            '{' => Some(TokenKind::LBrace),
            '}' => Some(TokenKind::RBrace),
            ',' => Some(TokenKind::Comma),
            ';' => Some(TokenKind::Semi),
            '.' => Some(TokenKind::Dot),
            _ => None,
        };

        if let Some(kind) = delimiter {
            self.advance();
            return Ok(self.token(kind, start_index, start_column, start_line, 1));
        }

        if is_operator_char(ch) {
            return Ok(self.lex_operator());
        }

        let error = LexError {
            position: self.make_position(start_index, start_column, start_line, 1),
            kind: LexErrorKind::UnexpectedCharacter(ch),
        };
        self.advance();
        Err(error)
    }

    fn lex_identifier(&mut self) -> Token {
        let start_index = self.index;
        let start_column = self.column;
        let start_line = self.line;
        let mut value = String::new();

        while let Some(ch) = self.peek(0) {
            if ch.is_alphanumeric() || ch == '_' || ch == '\'' {
                value.push(ch);
                self.advance();
            } else {
                break;
            }
        }

        let length = self.index - start_index;
        let kind = match value.as_str() {
            "import" => TokenKind::Import,
            "infix" => TokenKind::Infix,
            "infixl" => TokenKind::Infixl,
            "infixr" => TokenKind::Infixr,
            "prefix" => TokenKind::Prefix,
            "postfix" => TokenKind::Postfix,
            "axiom" => TokenKind::Axiom,
            "define" => TokenKind::Define,
            "theorem" => TokenKind::Theorem,
            "lemma" => TokenKind::Lemma,
            "corollary" => TokenKind::Corollary,
            "proof" => TokenKind::Proof,
            "suppose" => TokenKind::Suppose,
            "fix" => TokenKind::Fix,
            "let" => TokenKind::Let,
            "then" => TokenKind::Then,
            "the" => TokenKind::The,
            "as" => TokenKind::As,
            "by" => TokenKind::By,
            "with" => TokenKind::With,
            "forall" => TokenKind::Forall,
            "exists" => TokenKind::Exists,
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "not" => TokenKind::Not,
            "Prop" => TokenKind::Prop,
            "Set" => TokenKind::Set,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "sorry" => TokenKind::Sorry,
            "enum" => TokenKind::Enum,
            "struct" => TokenKind::Struct,
            "lambda" => TokenKind::Lambda,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "for" => TokenKind::For,
            "return" => TokenKind::Return,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            _ => TokenKind::Identifier(value),
        };

        self.token(kind, start_index, start_column, start_line, length)
    }

    fn lex_number(&mut self) -> Token {
        let start_index = self.index;
        let start_column = self.column;
        let start_line = self.line;
        let mut value = String::new();

        while let Some(ch) = self.peek(0) {
            if ch.is_ascii_digit() {
                value.push(ch);
                self.advance();
            } else {
                break;
            }
        }

        // A dot belongs to a number only when followed by a fractional digit.
        if self.peek(0) == Some('.') && self.peek(1).is_some_and(|ch| ch.is_ascii_digit()) {
            value.push('.');
            self.advance();

            while let Some(ch) = self.peek(0) {
                if ch.is_ascii_digit() {
                    value.push(ch);
                    self.advance();
                } else {
                    break;
                }
            }
        }

        let length = self.index - start_index;
        self.token(
            TokenKind::Number(value),
            start_index,
            start_column,
            start_line,
            length,
        )
    }

    fn lex_string(&mut self) -> Result<Token, LexError> {
        let start_index = self.index;
        let start_column = self.column;
        let start_line = self.line;
        let mut value = String::new();

        self.advance();

        while let Some(ch) = self.peek(0) {
            if ch == '"' {
                self.advance();
                let length = self.index - start_index;
                return Ok(self.token(
                    TokenKind::String(value),
                    start_index,
                    start_column,
                    start_line,
                    length,
                ));
            }

            if ch == '\\' {
                let escape_start_index = self.index;
                let escape_start_column = self.column;
                let escape_start_line = self.line;
                self.advance();
                match self.peek(0) {
                    Some('"') => {
                        value.push('"');
                        self.advance();
                    }
                    Some('\\') => {
                        value.push('\\');
                        self.advance();
                    }
                    Some('n') => {
                        value.push('\n');
                        self.advance();
                    }
                    Some('r') => {
                        value.push('\r');
                        self.advance();
                    }
                    Some('t') => {
                        value.push('\t');
                        self.advance();
                    }
                    Some(other) => {
                        let escape_length = if other == '\r' && self.peek(1) == Some('\n') {
                            3
                        } else {
                            2
                        };
                        let error = LexError {
                            position: self.make_position(
                                escape_start_index,
                                escape_start_column,
                                escape_start_line,
                                escape_length,
                            ),
                            kind: LexErrorKind::InvalidEscape(other),
                        };
                        self.advance();
                        return Err(error);
                    }
                    None => {
                        return Err(LexError {
                            position: self.make_position(
                                start_index,
                                start_column,
                                start_line,
                                self.index - start_index,
                            ),
                            kind: LexErrorKind::UnterminatedString,
                        });
                    }
                }
            } else {
                // advance consumes CRLF together, but string values preserve both characters.
                if ch == '\r' && self.peek(1) == Some('\n') {
                    value.push('\r');
                    value.push('\n');
                } else {
                    value.push(ch);
                }
                self.advance();
            }
        }

        Err(LexError {
            position: self.make_position(
                start_index,
                start_column,
                start_line,
                self.index - start_index,
            ),
            kind: LexErrorKind::UnterminatedString,
        })
    }

    fn lex_operator(&mut self) -> Token {
        let start_index = self.index;
        let start_column = self.column;
        let start_line = self.line;
        let mut value = String::new();

        // Operator runs are maximal, except that a comment opener ends the run.
        while let Some(ch) = self.peek(0) {
            if ch == '/' && self.peek(1) == Some('/') {
                break;
            }
            if is_operator_char(ch) {
                value.push(ch);
                self.advance();
            } else {
                break;
            }
        }

        let length = self.index - start_index;
        let kind = match value.as_str() {
            ":" => TokenKind::Colon,
            ":=" => TokenKind::ColonEq,
            "=>" => TokenKind::FatArrow,
            "<=>" => TokenKind::DoubleArrow,
            "|" => TokenKind::Pipe,
            _ => TokenKind::Operator(value),
        };
        self.token(kind, start_index, start_column, start_line, length)
    }

    fn lex_quoted_operator(&mut self) -> Result<Token, LexError> {
        let start_index = self.index;
        let start_column = self.column;
        let start_line = self.line;
        self.advance();

        // Reuse identifier lexing so reserved words cannot be quoted as operators.
        let identifier = if self
            .peek(0)
            .is_some_and(|ch| ch.is_alphabetic() || ch == '_')
        {
            match self.lex_identifier().content {
                TokenKind::Identifier(name) => Some(name),
                _ => None,
            }
        } else {
            None
        };

        let complete_identifier = self.peek(0) == Some('`');
        while self.peek(0).is_some_and(|ch| ch != '`') {
            self.advance();
        }
        if self.peek(0).is_none() {
            return Err(LexError {
                position: self.make_position(
                    start_index,
                    start_column,
                    start_line,
                    self.index - start_index,
                ),
                kind: LexErrorKind::UnterminatedQuotedOperator,
            });
        }
        self.advance();
        let length = self.index - start_index;
        match (identifier, complete_identifier) {
            (Some(name), true) => Ok(self.token(
                TokenKind::Operator(name),
                start_index,
                start_column,
                start_line,
                length,
            )),
            _ => Err(LexError {
                position: self.make_position(start_index, start_column, start_line, length),
                kind: LexErrorKind::InvalidQuotedOperator,
            }),
        }
    }

    fn skip_ignored(&mut self) {
        loop {
            while let Some(ch) = self.peek(0) {
                if ch.is_whitespace() {
                    self.advance();
                } else {
                    break;
                }
            }

            if self.peek(0) == Some('/') && self.peek(1) == Some('/') {
                while let Some(ch) = self.peek(0) {
                    if ch == '\n' || ch == '\r' {
                        break;
                    }
                    self.advance();
                }
                continue;
            }

            break;
        }
    }

    fn advance(&mut self) {
        let Some(ch) = self.peek(0) else {
            return;
        };

        // CRLF advances two character offsets but only one source line.
        if ch == '\r' {
            self.index += 1;
            if self.peek(0) == Some('\n') {
                self.index += 1;
            }
            self.line += 1;
            self.column = 1;
            return;
        }

        self.index += 1;
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
    }

    fn peek(&self, offset: u32) -> Option<char> {
        let index = self.index.checked_add(offset)? as usize;
        self.chars.get(index).copied()
    }

    fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(offset, expected)| self.peek(offset as u32) == Some(expected))
    }

    fn token(
        &self,
        kind: TokenKind,
        start_index: u32,
        start_column: u32,
        start_line: u32,
        length: u32,
    ) -> Token {
        Token {
            content: kind,
            position: self.make_position(start_index, start_column, start_line, length),
        }
    }

    fn make_position(
        &self,
        start_index: u32,
        start_column: u32,
        start_line: u32,
        length: u32,
    ) -> TokenPosition {
        TokenPosition {
            file_id: self.file_id,
            index: start_index,
            column: start_column,
            line: start_line,
            length,
        }
    }
}

impl Iterator for Lexer {
    type Item = Result<Token, LexError>;

    fn next(&mut self) -> Option<Self::Item> {
        // Unlike lex(), the iterator uses None rather than yielding an EOF token.
        match self.next_token() {
            Ok(token) if matches!(token.content, TokenKind::Eof) => None,
            result => Some(result),
        }
    }
}

fn is_operator_char(ch: char) -> bool {
    return matches!(
        ch,
        '=' | '+'
            | '-'
            | '*'
            | '/'
            | '%'
            | '^'
            | '&'
            | '|'
            | '#'
            | '~'
            | '@'
            | '$'
            | '?'
            | '<'
            | '>'
            | '!'
            | ':'
            | '\\'
    );
}

pub fn lex(source: &str, file_id: FileID) -> Result<Vec<Token>, LexError> {
    Lexer::lex(source, file_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        Lexer::lex(source, FileID(7))
            .unwrap()
            .into_iter()
            .map(|token| token.content)
            .collect()
    }

    #[test]
    fn lexes_new_introduction_keywords_and_reserved_pipe() {
        assert_eq!(
            kinds("fix x; let! x; let !; | || |="),
            vec![
                TokenKind::Fix,
                TokenKind::Identifier("x".to_owned()),
                TokenKind::Semi,
                TokenKind::LetBang,
                TokenKind::Identifier("x".to_owned()),
                TokenKind::Semi,
                TokenKind::Let,
                TokenKind::Operator("!".to_owned()),
                TokenKind::Semi,
                TokenKind::Pipe,
                TokenKind::Operator("||".to_owned()),
                TokenKind::Operator("|=".to_owned()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lexes_keywords_and_identifiers() {
        assert_eq!(
            kinds("theorem identity suppose P : Prop;"),
            vec![
                TokenKind::Theorem,
                TokenKind::Identifier("identity".to_string()),
                TokenKind::Suppose,
                TokenKind::Identifier("P".to_string()),
                TokenKind::Colon,
                TokenKind::Prop,
                TokenKind::Semi,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn import_is_reserved_and_use_is_an_identifier() {
        assert_eq!(
            kinds("import use `use`"),
            vec![
                TokenKind::Import,
                TokenKind::Identifier("use".to_owned()),
                TokenKind::Operator("use".to_owned()),
                TokenKind::Eof,
            ]
        );
        assert!(Lexer::lex("`import`", FileID(7)).is_err());
    }

    #[test]
    fn lexes_core_operators_and_unique_exists() {
        assert_eq!(
            kinds("exists! x : A { x = x }"),
            vec![
                TokenKind::ExistsBang,
                TokenKind::Identifier("x".to_string()),
                TokenKind::Colon,
                TokenKind::Identifier("A".to_string()),
                TokenKind::LBrace,
                TokenKind::Identifier("x".to_string()),
                TokenKind::Operator("=".to_owned()),
                TokenKind::Identifier("x".to_string()),
                TokenKind::RBrace,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lexes_multi_character_operators() {
        assert_eq!(
            kinds(":= != -> => <=> :: !:"),
            vec![
                TokenKind::ColonEq,
                TokenKind::Operator("!=".to_owned()),
                TokenKind::Operator("->".to_owned()),
                TokenKind::FatArrow,
                TokenKind::DoubleArrow,
                TokenKind::Operator("::".to_owned()),
                TokenKind::Operator("!:".to_owned()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lexes_custom_operator_runs() {
        assert_eq!(
            Lexer::lex("a <*> b", FileID(1))
                .unwrap()
                .into_iter()
                .map(|token| token.content)
                .collect::<Vec<_>>(),
            vec![
                TokenKind::Identifier("a".to_string()),
                TokenKind::Operator("<*>".to_string()),
                TokenKind::Identifier("b".to_string()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lexes_quoted_identifier_operators_without_changing_bare_identifiers() {
        let tokens = Lexer::lex("subset `subset` `α_2'`", FileID(7)).unwrap();
        assert_eq!(
            tokens
                .iter()
                .map(|token| &token.content)
                .collect::<Vec<_>>(),
            vec![
                &TokenKind::Identifier("subset".to_owned()),
                &TokenKind::Operator("subset".to_owned()),
                &TokenKind::Operator("α_2'".to_owned()),
                &TokenKind::Eof,
            ]
        );
        assert_eq!(tokens[1].position.index, 7);
        assert_eq!(tokens[1].position.column, 8);
        assert_eq!(tokens[1].position.length, 8);
        assert_eq!(tokens[2].position.length, 6);
    }

    #[test]
    fn rejects_invalid_and_unterminated_quoted_operators() {
        for source in ["``", "`1name`", "`a-b`", "`=`", "`and`"] {
            let error = Lexer::lex(source, FileID(7)).unwrap_err();
            assert_eq!(error.kind, LexErrorKind::InvalidQuotedOperator, "{source}");
            assert_eq!(error.position.length, source.chars().count() as u32);
        }
        let error = Lexer::lex("`subset", FileID(7)).unwrap_err();
        assert_eq!(error.kind, LexErrorKind::UnterminatedQuotedOperator);
        assert_eq!(error.position.length, 7);

        let mut lexer = Lexer::new("`bad-name` next", FileID(7)).unwrap();
        assert_eq!(
            lexer.next().unwrap().unwrap_err().kind,
            LexErrorKind::InvalidQuotedOperator
        );
        assert_eq!(
            lexer.next().unwrap().unwrap().content,
            TokenKind::Identifier("next".to_owned())
        );
    }

    #[test]
    fn custom_operator_runs_can_contain_reserved_operator_characters() {
        assert_eq!(
            kinds("a +: b =+ c"),
            vec![
                TokenKind::Identifier("a".to_string()),
                TokenKind::Operator("+:".to_string()),
                TokenKind::Identifier("b".to_string()),
                TokenKind::Operator("=+".to_string()),
                TokenKind::Identifier("c".to_string()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn operator_runs_stop_before_comments() {
        assert_eq!(
            kinds("a+// comment\nb"),
            vec![
                TokenKind::Identifier("a".to_string()),
                TokenKind::Operator("+".to_string()),
                TokenKind::Identifier("b".to_string()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn string_values_preserve_crlf() {
        let tokens = Lexer::lex("\"a\r\nb\"\r\nnext", FileID(3)).unwrap();

        assert_eq!(tokens[0].content, TokenKind::String("a\r\nb".to_string()));
        assert_eq!(tokens[1].content, TokenKind::Identifier("next".to_string()));
        assert_eq!(tokens[1].position.line, 3);
    }

    #[test]
    fn iterator_advances_after_unexpected_characters() {
        let mut lexer = Lexer::new("a\u{0}b", FileID(3)).unwrap();

        assert_eq!(
            lexer.next().unwrap().unwrap().content,
            TokenKind::Identifier("a".to_string())
        );
        assert_eq!(
            lexer.next().unwrap().unwrap_err().kind,
            LexErrorKind::UnexpectedCharacter('\0')
        );
        assert_eq!(
            lexer.next().unwrap().unwrap().content,
            TokenKind::Identifier("b".to_string())
        );
        assert!(lexer.next().is_none());
    }

    #[test]
    fn lexes_numbers_strings_and_comments() {
        assert_eq!(
            Lexer::lex("n := 123 // comment\n\"hello\\nworld\"", FileID(3))
                .unwrap()
                .into_iter()
                .map(|token| token.content)
                .collect::<Vec<_>>(),
            vec![
                TokenKind::Identifier("n".to_string()),
                TokenKind::ColonEq,
                TokenKind::Number("123".to_string()),
                TokenKind::String("hello\nworld".to_string()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lexes_decimal_numbers_without_consuming_delimiters() {
        assert_eq!(
            kinds("12.34 7. 8.foo .5 1.2.3"),
            vec![
                TokenKind::Number("12.34".to_string()),
                TokenKind::Number("7".to_string()),
                TokenKind::Dot,
                TokenKind::Number("8".to_string()),
                TokenKind::Dot,
                TokenKind::Identifier("foo".to_string()),
                TokenKind::Dot,
                TokenKind::Number("5".to_string()),
                TokenKind::Number("1.2".to_string()),
                TokenKind::Dot,
                TokenKind::Number("3".to_string()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn tracks_unicode_character_offsets_and_line_columns() {
        let tokens = Lexer::lex("α + β\nlet γ : Set;", FileID(9)).unwrap();

        assert_eq!(tokens[0].position.index, 0);
        assert_eq!(tokens[0].position.line, 1);
        assert_eq!(tokens[0].position.column, 1);
        assert_eq!(tokens[0].position.length, 1);

        assert_eq!(tokens[4].position.index, 10);
        assert_eq!(tokens[4].position.line, 2);
        assert_eq!(tokens[4].position.column, 5);
    }

    #[test]
    fn tracks_token_lengths_and_mixed_line_endings() {
        let tokens = Lexer::lex("αβ 12.5 !:\rγ\r\nδ\nx", FileID(9)).unwrap();
        assert_eq!(tokens[0].position.length, 2);
        assert_eq!(tokens[1].position.length, 4);
        assert_eq!(tokens[2].position.length, 2);
        for (token, (index, line)) in tokens[3..6].iter().zip([(11, 2), (14, 3), (16, 4)]) {
            assert_eq!(token.position.index, index);
            assert_eq!(token.position.line, line);
            assert_eq!(token.position.column, 1);
        }
    }

    #[test]
    fn reports_unterminated_string() {
        let error = Lexer::lex("\"unterminated", FileID(5)).unwrap_err();
        assert_eq!(error.kind, LexErrorKind::UnterminatedString);
        assert_eq!(error.position.index, 0);
        assert_eq!(error.position.line, 1);
        assert_eq!(error.position.column, 1);
    }

    #[test]
    fn reports_invalid_string_escape() {
        let error = Lexer::lex("\"bad\\q\"", FileID(5)).unwrap_err();
        assert_eq!(error.kind, LexErrorKind::InvalidEscape('q'));
        assert_eq!(error.position.index, 4);
        assert_eq!(error.position.length, 2);
    }

    #[test]
    fn lexes_mod_as_an_identifier() {
        assert_eq!(
            kinds("mod"),
            vec![TokenKind::Identifier("mod".to_string()), TokenKind::Eof]
        );
    }

    #[test]
    fn lexes_the_and_crlf_positions() {
        let tokens = Lexer::lex("the x : A;\r\nthen P;", FileID(11)).unwrap();

        assert_eq!(tokens[0].content, TokenKind::The);
        assert_eq!(tokens[0].position.line, 1);
        assert_eq!(tokens[0].position.column, 1);

        let then = tokens
            .iter()
            .find(|token| token.content == TokenKind::Then)
            .unwrap();
        assert_eq!(then.position.line, 2);
        assert_eq!(then.position.column, 1);
    }
}
