#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub content: TokenKind,
    pub position: TokenPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileID(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenPosition {
    pub file_id: FileID,
    pub index: u32,  // Character offset in the source file
    pub column: u32, // Character column of the first character
    pub line: u32,
    pub length: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    // Literals
    Identifier(String),
    String(String),
    Number(String),

    // Keywords
    Import,
    Infix, // non-associative operators, requires parentheses
    Infixl,
    Infixr,
    Prefix,
    Postfix,
    Axiom,
    Define,
    Theorem,
    Lemma,
    Corollary,
    Proof,
    Suppose, // hypothesis declaration
    Fix,
    Let, // hypothesis declaration
    LetBang,
    Then,
    The,
    As,
    By,
    With,
    Forall,
    Exists,
    ExistsBang,
    And,
    Or,
    Not,
    Prop,
    Set,
    True,
    False,
    Sorry,

    Enum,
    Struct,
    Lambda,

    // Imperative Keywords
    If,
    Else,
    While,
    For,
    Return,
    Break,
    Continue,

    // Delimiters
    LParen,   // (
    RParen,   // )
    LBracket, // [
    RBracket, // ]
    LBrace,   // {
    RBrace,   // }
    Comma,    // ,
    Semi,     // ;
    Dot,      // .
    Pipe,     // |

    // Reserved syntax and operators
    Colon,       // :
    ColonEq,     // :=
    FatArrow,    // =>
    DoubleArrow, // <=>
    Operator(String),

    Eof, // End of file
}
