use crate::syntax::token::FileID;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSpan {
    pub file_id: FileID,
    pub start_char: u32,
    pub end_char: u32,
    pub start_line: u32,
    pub start_column: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node<T> {
    pub id: NodeId,
    pub span: SourceSpan,
    pub kind: T,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AstFile {
    pub declarations: Vec<Node<Declaration>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Declaration {
    Import {
        path: Vec<String>,
        alias: Option<String>,
        operator: Option<Node<OperatorImport>>,
    },
    Structure {
        symbol: Node<IntroducedSymbol>,
        concept: String,
        parameters: Vec<Node<IntroducedSymbol>>,
        body: Vec<Node<Statement>>,
    },
    Define {
        symbols: Vec<Node<IntroducedSymbol>>,
        condition: Node<Expression>,
        label: Option<String>,
        sources: Vec<Vec<String>>,
    },
    Theorem {
        kind: TheoremKind,
        name: String,
        signature: Vec<Node<Statement>>,
        proof: Option<Vec<Node<Statement>>>,
    },
    Proof {
        path: Vec<String>,
        body: Vec<Node<Statement>>,
    },
    Axiom {
        declaration: Box<Node<Declaration>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorImport {
    pub operator: String,
    pub fixity: Option<Fixity>,
    pub alias: Option<Node<OperatorAlias>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorAlias {
    pub operator: String,
    pub fixity: Fixity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TheoremKind {
    Theorem,
    Lemma,
    Corollary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    Suppose {
        proposition: Node<Expression>,
        label: Option<String>,
        body: Option<Vec<Node<Statement>>>,
    },
    Fix {
        symbols: Vec<Node<IntroducedSymbol>>,
        condition: Node<Expression>,
        label: Option<String>,
        body: Option<Vec<Node<Statement>>>,
    },
    Let {
        symbols: Vec<Node<IntroducedSymbol>>,
        condition: Node<Expression>,
        unique: bool,
        label: Option<String>,
        sources: Vec<Vec<String>>,
        body: Option<Vec<Node<Statement>>>,
    },
    Then {
        proposition: Node<Expression>,
        label: Option<String>,
        sources: Vec<Vec<String>>,
    },
    Sorry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntroducedSymbol {
    Identifier(String),
    Operator { operator: String, fixity: Fixity },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Associativity {
    Left,
    Right,
    Non,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixity {
    Infix {
        precedence: u16,
        associativity: Associativity,
    },
    Prefix {
        precedence: u16,
    },
    Postfix {
        precedence: u16,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperatorForm {
    Prefix,
    Infix,
    Postfix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantifier {
    Forall,
    Exists,
    ExistsUnique,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expression {
    Identifier(String),
    Number(String),
    String(String),
    Boolean(bool),
    OperatorValue {
        operator: String,
        form: Option<OperatorForm>,
    },
    Application {
        function: Box<Node<Expression>>,
        arguments: Vec<Node<Expression>>,
    },
    Dot {
        base: Box<Node<Expression>>,
        field: Box<Node<Expression>>,
    },
    Tuple(Vec<Node<Expression>>),
    Set(Vec<Node<Expression>>),
    SetBuilder {
        variable: String,
        domain: Option<Box<Node<Expression>>>,
        predicate: Box<Node<Expression>>,
    },
    Lambda {
        parameter: String,
        domain: Box<Node<Expression>>,
        body: Box<Node<Expression>>,
    },
    Quantified {
        quantifier: Quantifier,
        symbols: Vec<Node<IntroducedSymbol>>,
        body: Box<Node<Expression>>,
    },
    And(Vec<Node<Expression>>),
    Or(Vec<Node<Expression>>),
    Implication {
        left: Box<Node<Expression>>,
        right: Box<Node<Expression>>,
    },
    Biconditional {
        left: Box<Node<Expression>>,
        right: Box<Node<Expression>>,
    },
    Juxtaposition {
        left: Box<Node<Expression>>,
        right: Box<Node<Expression>>,
    },
    Infix {
        operator: String,
        associativity: Associativity,
        left: Box<Node<Expression>>,
        right: Box<Node<Expression>>,
    },
    SharedInfix {
        operator: String,
        associativity: Associativity,
        left: Vec<Node<Expression>>,
        right: Box<Node<Expression>>,
    },
    Prefix {
        operator: String,
        operand: Box<Node<Expression>>,
    },
    Postfix {
        operator: String,
        operand: Box<Node<Expression>>,
    },
}
