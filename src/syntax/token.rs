pub struct Token {
    pub content: TokenKind,
    pub position: TokenPosition,
}

pub struct FileID(pub u32);

pub struct TokenPosition {
    pub file_id: FileID,
    pub index: u32, // Index of the first character in the file string
    pub column: u32, // Index of the first character in the line
    pub line: u32,
    pub length: u16,
}

pub enum TokenKind {
    // Literals
    Identifier(String),
    String(String),
    Number(String),

    // Keywords
    Use,
    Infix, // non-associative operators, requires parentheses
    Infixl,
    Infixr,
    Define,
    Theorem,
    Proof,
    Suppose, // hypothesis declaration
    Let, // hypothesis declaration
    Then,
    As,
    By,
    With,
    Forall,
    Exists,
    And,
    Or,
    Not,
    Prop,
    Set,
    True,
    False,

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

    // Core Operators
    Colon,    // :
    NotColon, // !:
    ColonEq,  // :=
    Eq,       // =
    NotEq,    // !=
    Arrow,    // ->
    FatArrow, // =>
    DoubleColon, // ::
    DoubleArrow, // <=>
    Operator(String), // Custom Operator

    Eof, // End of file
}