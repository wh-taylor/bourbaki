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
    Use {
        path: Vec<String>,
        alias: Option<String>,
    },
    Define {
        name: String,
        parameters: Vec<Parameter>,
        type_annotation: Option<Node<Term>>,
        body: Option<Vec<Node<Statement>>>,
        value: Option<Expression>,
    },
    AxiomDefine {
        name: String,
        parameters: Vec<Parameter>,
        type_annotation: Node<Term>,
    },
    AxiomTheorem {
        name: String,
        signature: Vec<Node<Statement>>,
    },
    Theorem {
        kind: TheoremKind,
        name: String,
        signature: Vec<Node<Statement>>,
        proof: Option<Vec<Node<Statement>>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub type_annotation: Option<Node<Term>>,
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
        proposition: Node<Proposition>,
        label: Option<String>,
    },
    SupposeBlock {
        proposition: Node<Proposition>,
        body: Vec<Node<Statement>>,
    },
    SupposeBindings(Vec<Binding>),
    Let(Vec<LetBinding>),
    The {
        binding: Binding,
        evidence: String,
    },
    Sorry,
    Then {
        proposition: Node<Proposition>,
        label: Option<String>,
        source: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub names: Vec<String>,
    pub type_annotation: Option<Node<Term>>,
    pub proposition: Option<Node<Proposition>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LetBinding {
    Value {
        name: String,
        type_annotation: Option<Node<Term>>,
        value: Option<Node<Term>>,
        proposition: Option<Node<Proposition>>,
    },
    Definite {
        name: String,
        description: Binding,
        evidence: String,
    },
    OperatorFixity {
        operator: String,
        fixity: Fixity,
        target: Option<Node<Term>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expression {
    Term(Node<Term>),
    Proposition(Node<Proposition>),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proposition {
    Term(Node<Term>),
    Identifier(String),
    Boolean(bool),
    Equality {
        left: Node<Term>,
        right: Node<Term>,
        negated: bool,
    },
    Membership {
        term: Node<Term>,
        set: Node<Term>,
    },
    Not(Box<Node<Proposition>>),
    And(Vec<Node<Proposition>>),
    Or(Vec<Node<Proposition>>),
    Implication {
        left: Box<Node<Proposition>>,
        right: Box<Node<Proposition>>,
    },
    Biconditional {
        left: Box<Node<Proposition>>,
        right: Box<Node<Proposition>>,
    },
    Forall {
        bindings: Vec<Binding>,
        body: Box<Node<Proposition>>,
    },
    Exists {
        bindings: Vec<Binding>,
        body: Box<Node<Proposition>>,
        unique: bool,
    },
    FunctionType {
        domain: Node<Term>,
        codomain: Node<Term>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Term {
    Identifier(String),
    Number(String),
    String(String),
    Boolean(bool),
    Application {
        function: Box<Node<Term>>,
        arguments: Vec<Node<Term>>,
    },
    OperatorValue {
        operator: String,
        fixity: Option<Fixity>,
    },
    Tuple(Vec<Node<Term>>),
    Set(Vec<Node<Term>>),
    SetBuilder {
        binding: Box<Binding>,
        proposition: Box<Node<Proposition>>,
    },
    Lambda {
        parameter: String,
        type_annotation: Option<Box<Node<Term>>>,
        body: Box<Expression>,
    },
    Dot {
        base: Box<Node<Term>>,
        field: String,
    },
    Juxtaposition {
        left: Box<Node<Term>>,
        right: Box<Node<Term>>,
    },
    Infix {
        operator: String,
        associativity: Associativity,
        left: Box<Node<Term>>,
        right: Box<Node<Term>>,
    },
    Prefix {
        operator: String,
        operand: Box<Node<Term>>,
    },
    Postfix {
        operator: String,
        operand: Box<Node<Term>>,
    },
    Arrow {
        domain: Box<Node<Term>>,
        codomain: Box<Node<Term>>,
    },
    TupleArrow {
        domains: Vec<Node<Term>>,
        codomain: Box<Node<Term>>,
    },
}
