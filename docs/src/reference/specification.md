# Complete Language Specification

This chapter defines the normative surface syntax, elaboration rules, proof objects, diagnostics, and implementation boundaries of Bourbaki. The [formal core](./core.md) is authoritative for meaning.

## 1. Lexical Syntax

Identifiers start with a Unicode alphabetic character or `_`, then continue with Unicode alphanumeric characters, `_`, or `'`. Operators are maximal runs of `operator_char` characters declared with `infix`, `prefix`, or `postfix`. Delimiters are not operator characters. The lexer scans each run as a whole, then maps exact built-in spellings (`:`, `!:`, `:=`, `=`, `!=`, `->`, `=>`, `::`, and `<=>`) to their dedicated token kinds; every other run becomes `Operator(spelling)`. A comment opener `//` terminates an operator run and begins a comment. Within an identifier, `'` is an identifier continuation character.

Whitespace is insignificant except inside strings and comments. Comments begin with `//` and continue to the end of the line.
Source files are limited to `u32::MAX - 1` Unicode scalar values so zero-based offsets and one-based line and column positions fit in `u32`; exceeding this limit is a lexical error.

Reserved words cannot be identifiers:

```text
use, as, infix, infixl, infixr, prefix, postfix, the, sorry,
define, axiom, theorem, lemma, corollary, proof,
suppose, let, then, with, by,
forall, exists, exists!, and, or, not,
Prop, Set, true, false,
enum, struct, lambda, if, else, while, for, return, break, continue
```

Numeric literals are base-10 numerals with an optional fractional part. If the decimal point is present, it must have at least one digit on each side; exponent notation is not supported. A trailing or leading decimal point is a separate `Dot` token; for example, `7.` is `Number("7")` followed by `Dot`, and `.5` is `Dot` followed by `Number("5")`. Other constants must be declared or defined.

## 2. Concrete Grammar

The grammar below is the normative precedence form. `ε` means an omitted value.

```text
file       ::= declaration*
declaration ::= use_decl | define_decl | axiom_define | theorem_decl
              | axiom_theorem | lemma_decl | corollary_decl

identifier ::= (UnicodeAlphabetic | "_") (UnicodeAlphanumeric | "_" | "'")*
name       ::= identifier
symbol     ::= identifier
label      ::= identifier
source     ::= identifier | dotted_name
dotted_name ::= identifier ("." identifier)*
string     ::= '"' string_char* '"'
string_char ::= UnicodeExceptQuoteAndBackslash | "\\" escape
escape     ::= '"' | "\\" | "n" | "r" | "t"
number     ::= ASCII_DIGIT+ ["." ASCII_DIGIT+]
operator   ::= Operator(spelling)
operator_char ::= "+" | "-" | "*" | "/" | "%" | "^" | "&" | "|" | "~"
                | "@" | "$" | "?" | "<" | ">" | "!" | "=" | ":" | "#"
                | "\\"
expression ::= proposition | term
integer    ::= ASCII_DIGIT+

use_decl   ::= "use" dotted_path ["as" identifier] ";"
dotted_path ::= identifier ("." identifier)*
define_decl ::= "define" symbol signature "{" statement* "}"
              | "define" symbol parameters ":=" expression ";"
axiom_define ::= "axiom" "define" symbol signature ";"

theorem_decl ::= "theorem" name "{" statement* "}"
                 "proof" "{" proof_statement* "}"
axiom_theorem ::= "axiom" "theorem" name "{" statement* "}"
lemma_decl ::= "lemma" name "{" statement* "}"
               "proof" "{" proof_statement* "}"
corollary_decl ::= "corollary" name "{" statement* "}"
                   "proof" "{" proof_statement* "}"

binding      ::= identifier [":" type] ["with" proposition]
binding_list ::= binding ("," binding)*
grouped_binding ::= identifier ("," identifier)* ":" type ["with" proposition]
let_binding  ::= identifier [":" type] ["=" term] ["with" proposition]
               | identifier ("," identifier)* ":" type
               | identifier "=" "the" binding ("{" proposition "}" | ", " proposition) "by" source
               | fixity_declaration ["=" term]
signature    ::= [ "[" parameters "]" ] [ ":" type ]
parameters   ::= parameter ("," parameter)*
parameter    ::= identifier [":" type]

statement  ::= "suppose" proposition ";"
             | "suppose" proposition "{" statement* "}"
             | "suppose" binding_list ";"
             | "suppose" grouped_binding ";"
             | "let" let_binding ";"
             | "the" binding ("{" proposition "}" | ", " proposition) "by" source ";"
             | "sorry" ";"
             | "then" proposition (["by" source] ["as" label]
                                  | ["as" label] ["by" source]) ";"
proof_statement ::= statement

proposition ::= implication
implication ::= biconditional ["=>" implication]
biconditional ::= disjunction ["<=>" biconditional]
disjunction ::= conjunction ("or" conjunction)*
conjunction ::= unary ("and" unary)*
unary      ::= "not" unary | quantified | atom
quantified ::= ("forall" | "exists" | "exists!") (binding_list | grouped_binding)
               ("{" proposition "}" | ", " proposition)
atom       ::= membership | equality | function_type | "(" proposition ")"
             | identifier | literal | true | false
             | "lambda" identifier [":" type] "{" expression "}"
             | "{" term ":" term "|" proposition "}"

equality   ::= term "=" term | term "!=" term
membership ::= term ":" type
function_type ::= type "->" type | "(" type ("," type)* ")" "->" type
term       ::= juxtaposition (operator juxtaposition)*
juxtaposition ::= atom_term atom_term*
atom_term  ::= identifier | literal | "{" expression_list "}" | "(" expression ")"
             | atom_term "[" expression_list "]" | atom_term "." identifier
expression ::= proposition | term
expression_list ::= expression ("," expression)*
type       ::= type_application | term
type_application ::= dotted_name "[" type_argument_list "]"
type_argument_list ::= type_argument ("," type_argument)*
type_argument ::= type | operator_argument
operator_argument ::= operator | fixity_annotation operator
fixity_annotation ::= ("infix" | "infixl" | "infixr" | "prefix" | "postfix") [precedence]
fixity_declaration ::= fixity_annotation operator
precedence ::= integer
```

The `operator` production accepts only an `Operator(spelling)` token. Exact reserved spellings `:`, `!:`, `:=`, `=`, `!=`, `->`, `=>`, `::`, and `<=>` are emitted as dedicated tokens and cannot be declared with a fixity. Other maximal runs, including `==`, are custom operator tokens.

Whitespace never creates a binding. Fixities are local: they may be declared by a `let` statement or attached to an operator argument in a type application. There are no module-global operator fixities.

## 2A. Lexical and AST Contract

The lexer emits these token kinds:

```text
Identifier, Number, String,
Use, Infix, Infixl, Infixr, Prefix, Postfix, Axiom, Define, Theorem, Lemma,
Corollary, Proof, Suppose, Let, Then, The, As, By, With, Forall, Exists,
ExistsBang, And, Or, Not, Prop, Set, True, False, Sorry, Enum, Struct, Lambda,
If, Else, While, For, Return, Break, Continue,
LParen, RParen, LBracket, RBracket, LBrace, RBrace, Comma, Semi, Dot,
Colon, NotColon, ColonEq, Eq, NotEq, Arrow, FatArrow, DoubleColon, DoubleArrow,
Operator, Eof
```

Comments are skipped by the lexer and are not tokens or AST nodes. Whitespace and comments are excluded from canonical AST serialization. String escapes are limited to `\"`, `\\`, `\n`, `\r`, and `\t`; any other escape is a lexical error. Raw CRLF inside a string is preserved as the two characters `\r\n`, while counting as one line break for source positions.

The canonical AST is a sum type with these required variants:

```text
AstFile { declarations: Declaration[] }
DeclarationUse { path: DottedName, alias: Identifier? }
DeclarationDefine { name: Symbol, parameters: Parameter[], type: Term?, body: Statement[]?, value: Term? }
DeclarationAxiomDefine { name: Symbol, parameters: Parameter[], type: Term }
DeclarationTheorem { kind: TheoremKind, name: Name, signature: Statement[], proof: ProofStatement[]? }
StatementSuppose { proposition: Proposition, label: Label? }
StatementLet { binding: LetBinding }
StatementThe { binding: Binding, evidence: Source }
StatementSorry
StatementThen { proposition: Proposition, label: Label?, source: Source? }
PropositionImplication { left: Proposition, right: Proposition }
PropositionBiconditional { left: Proposition, right: Proposition }
PropositionAnd { left: Proposition, right: Proposition }
PropositionOr { left: Proposition, right: Proposition }
PropositionNot { proposition: Proposition }
PropositionForall { bindings: Binding[], body: Proposition }
PropositionExists { bindings: Binding[], body: Proposition, unique: Bool }
PropositionEquality { left: Term, right: Term }
PropositionMembership { term: Term, set: Term }
TermVariable { name: Identifier }
TermConstant { name: DottedName }
TermNumber { digits: String }
TermApplication { function: Term, arguments: Term[] }
TermOperator { operator: Operator, fixity: Fixity? }
TermTuple { elements: Term[] }
TermSet { elements: Term[] }
TermDot { base: Term, field: Identifier }
TermJuxtaposition { left: Term, right: Term }
TermInfix { operator: DottedName, associativity: Associativity,
            left: Term, right: Term }
TermPrefix { operator: DottedName, operand: Term }
TermPostfix { operator: DottedName, operand: Term }
TermArrow { domain: Term, codomain: Term }
TermTupleArrow { domains: Term[], codomain: Term }
```

Every AST node includes:

```text
span: SourceSpan
node_id: CanonicalNodeId
```

`node_id` is local to the parsed file and is not included in canonical proof hashes.

The Rust-facing representation uses:

```rust
pub struct SourceSpan {
    pub file_id: u32,
    pub start_char: u32,
    pub end_char: u32,
    pub start_line: u32,
    pub start_column: u32,
}

pub struct CanonicalNodeId {
    pub file_hash: [u8; 32],
    pub node_index: u32,
}

pub type DeclarationId = CanonicalNodeId;
pub type ProofNodeId = CanonicalNodeId;
pub type TheoremId = CanonicalNodeId;
pub type TrustId = CanonicalNodeId;
```

Character offsets are Unicode scalar-value offsets, not UTF-8 byte offsets. Line numbering starts at 1 and column numbering starts at 1. A half-open span is `start_char..end_char`.

The missing AST support types are:

```text
SourceSpan
Parameter { name: Identifier, type: Term? }
LetBinding
  = Arbitrary { name: Identifier, type: Term }
  | Equality { name: Identifier, term: Term }
  | Constrained { name: Identifier, type: Term, property: Proposition? }
  | Witness { name: Identifier, type: Term, property: Proposition?, evidence: Source }
  | Definite { name: Identifier, description: Binding, evidence: Source }
  | OperatorFixity { fixity: Fixity, operator: Operator, target: Term? }
Fixity = Infix { precedence: Integer, associativity: Associativity }
       | Prefix { precedence: Integer }
       | Postfix { precedence: Integer }
Associativity = Left | Right | Non
TheoremKind = Theorem | Lemma | Corollary
ProofObject
```

`TermOperator` represents an operator value passed as a type argument, optionally with its local fixity. The fixity affects parsing in the containing declaration or statement scope; it is notation metadata, not an additional mathematical argument to the structure.

## 3. Operator Precedence

The fixed precedence levels are defined by integer values in the fixed internal precedence table below. Larger values bind more tightly.

Juxtaposition means multiplication for adjacent terms. It is resolved as multiplication only when the left term is not an identifier in the function namespace and the expression is not followed by `[` as a function application.

Juxtaposition is parsed before declared operators and has fixed precedence above declared infix operators. It always forms a `TermJuxtaposition` node during AST construction. After name resolution, it may elaborate to:

* multiplication for numeric or ring-like terms;
* implicit scalar multiplication for named algebra types;
* an ambiguity diagnostic if no unique operation can be resolved.

The kernel does not infer the meaning of juxtaposition. Resolution must select a declared multiplication operation or reject it.

Infix, prefix, and postfix AST construction is deterministic:

* `infixl` parses equal-precedence neighboring operators from the left;
* `infixr` parses equal-precedence neighboring operators from the right;
* `infix` rejects a second adjacent operator at the same precedence;
* prefix operators bind from the operator through the longest valid operand;
* postfix operators bind to the preceding atom and then bind at their declared precedence;

Using a custom operator without an active local fixity rejects with `B0018`. A fixity declared later in the block does not apply retroactively. Redeclaring the same operator in one scope rejects with `B0019`; a nested scope may shadow an outer fixity.

Bracket syntax always denotes function application, and its function may be any `atom_term`, including a parenthesized expression, dotted selection, or prior application. `f x` is never function application; it means multiplication. An unparenthesized ambiguity is rejected rather than guessed.

Custom symbolic operators are available only after a local fixity declaration. Fixity can be introduced either by a `let` statement or by annotating an operator argument in a type application:

```brk
let infix 50 ~~;
let infixl 50 +;
let infixr 40 ^;
let prefix 70 !;
let postfix 80 ?;
```

An operator alias can be introduced with `= term`:

```brk
let infixl * = G.(*);
```

An operator parameter can carry its fixity into a definition body:

```brk
define G : Group[infixl 50 *] {
    ...
}
```

The same form is available in a definition parameter type, for example `define f[G : Group[infixl 50 *]] : Prop { ... }`; the fixity is available in `f`'s body. Both forms introduce notation local to the containing statement block. A fixity in a definition's type is available in its body; one in a `suppose` binding is available after that statement; a `let` fixity is available after its statement. Nested blocks inherit these fixities, may shadow them, and do not export their own declarations. Do not declare the same operator twice in one scope.

An unannotated operator argument such as `Group[*]` supplies the operation but no fixity; use `Group[infixl 50 *]` when the body needs infix notation. Without an explicit precedence, precedence defaults to 50; the required keyword determines associativity. A `let` fixity declaration without `= term` resolves its operator in the active environment; with `= term`, it aliases the operator to that target.

Precedence values are integers from 1 through 199. Fixed syntax reserves all levels from 200 upward. Operators with the same precedence associate according to their fixity declaration. Redeclaring a fixity in the same scope is an error.

Fixed internal precedence is:

* dot and bracket application: 400;
* juxtaposition: 300;
* custom infix operators: 1 through 199;
* typed membership and equality: 200;
* `not`: 190;
* `and`: 180;
* `or`: 170;
* `=>`: 160;
* `<=>`: 150;
* `forall` and `exists`: 140.

Thus all custom operators bind at levels below juxtaposition and dot/bracket application.

## 4. Binding and Scope

Bourbaki has lexical scope.

* Every declaration is accessible.
* Modules are named by dotted paths.
* `use module.path;` makes the top module available for qualified access.
* `use module.path.Name;` imports `Name` into the local scope.
* `use module.path.Name as Alias;` imports `Name` under `Alias`.
* A theorem signature is a scope containing every signature premise and the goal.
* A proof block is a child scope of its theorem signature.
* `suppose P { ... }` introduces $P$ only inside the block and adds $P => Q$ outside if $Q$ is proved.
* `let` variables are visible to the end of the current block.
* `the` definite witnesses are visible only to the end of the current block and may not escape through a conclusion.
* Quantifier variables shadow outer variables only when explicitly scoped; otherwise their names must be unique in the quantifier body.
* Witness variables escape neither the block nor a conclusion that mentions them.
* Operator aliases are local to the block containing `let infix`.

Declaration collection precedes name resolution. Forward references to later declarations are permitted only when declaration collection has completed and the dependency graph is acyclic. Forward references that create a cycle are rejected with `B0023`.

## 5. Namespaces

Bourbaki has five namespaces:

1. Terms and constants
2. Operators
3. Theorems and proof facts
4. Structure labels
5. Modules

A name may occupy namespaces independently. Dotted paths resolve module and declaration names. Dot lookup also resolves structure-instance fields and record fields. `S.field` is invalid if `S` is neither a module, structure instance, nor record.

An identifier may not shadow a reserved word. Labels must be unique in the scope. An explicit `as name` label is required to cite a named result; unnamed conclusions remain in the context but cannot be cited.

## 6. Declaration Elaboration

### `suppose`

`suppose P as H;`:

1. Type-checks $P : Prop$.
2. Introduces $P$ into $\Gamma$.
3. Binds $H$, if supplied, to the proof fact $P$.

In a theorem signature, every premise must be reintroduced in the proof block. This is a completeness rule, not an inference rule.

Grouped declarations are sugar. `suppose P, Q : Prop;` means two flat suppositions:

```text
suppose P : Prop;
suppose Q : Prop;
```

Similarly, `let x, y : A;` means two separate fresh local introductions. Quantifier binding lists such as `forall x, y : A { P }` bind in the same scope and desugar to nested quantified propositions.

### `let`

Canonical rules are:

* `let x : A;` desugars to `let x with x : A;`.
* `let x = y;` desugars to `let x with x = y;`.
* `let x : A with P[x];` desugars to `let x with x : A and P[x];`.
* `let x : A with P[x] by E;` desugars to `let x with x : A and P[x] by E;`.

A plain `let x : A` introduces an arbitrary fresh element for universal reasoning. It never eliminates an existential. Witness extraction requires `by E`, a fresh witness, and scope-safe elimination.

### `exists!` and `the`

`exists! x : A { P }` means that exactly one member of $A$ satisfies $P$:

```brk
exists x : A {
    P[x] and forall y : A {
        P[y] => y = x
    }
}
```

It is a proposition sugar and may appear in `suppose`, `then`, theorem signatures, or proof contexts.

`the x : A { P } by E` introduces a definite witness. $E$ must prove `exists! x : A { P }`. The witness is local and may be used only in the remaining scope.

```brk
the x : A { P[x] } by uniqueness;
then P[x];
```

The checked alias form is:

```brk
let x = the y : A { P[y] } by uniqueness;
then P[x];
```

The alias form introduces `x` as the definite witness and adds `x : A` and `P[x]` to $\Gamma`. It also makes the original equality/uniqueness facts available as local consequences.

### `then`

`then Q as L by H;` elaborates in the following order:

1. Parse and type-check $Q$.
2. If `H` is supplied, restrict derivation to named facts or theorems in $\Gamma$.
3. Use only the trusted kernel and selected definitional reductions.
4. Add $Q$ to $\Gamma$.
5. Bind $L$ to $Q$, if supplied.

Uncited `then Q` may use all facts in $\Gamma$, but every derivation must terminate in a kernel proof object.

`by` accepts exactly one source:

```text
then Q by H;
then Q as L by H;
```

Multiple sources must be a named conjunction or theorem, not a comma-separated `by` list.

A source name resolves to a proof fact in $\Gamma$ or to a theorem proof object. It may not resolve to a definition, arbitrary element, witness name, or operator alias. The kernel first verifies that the cited object has the exact conclusion required by $Q$, or is an applicable implication/rule source with one kernel elimination step.

`then Q by H` performs no implicit multi-step search. It may apply at most:

* one exact fact lookup;
* one named implication elimination;
* one definitional normalization;
* conjunction eliminations explicitly encoded in the named theorem shape.

### `define`

An ordinary definition may introduce no unproved proposition. Transparent definitions add definitional equalities. Specification definitions add predicates and named requirement components.

### `axiom define`

`axiom define` may introduce only a primitive constant or primitive function signature. It is not used for propositions. It extends the trusted assumption set with the declaration signature.

```brk
axiom define successor[x : Set] : Set;
```

### `axiom theorem`

`axiom theorem` introduces a proposition without a proof block. It is exported as a trusted axiom fact. Every use of it adds a dependency on the axiom.

### `theorem`

A theorem has exactly one signature goal. A proof is complete only if:

1. every signature premise is reintroduced;
2. all proof-block scopes are closed;
3. no witness escapes its scope;
4. the proof block derives the signature goal;
5. no unproved placeholder remains.

Forward proof references are permitted only after declaration collection and only if they do not create a dependency cycle.

Elaboration of a theorem is required to perform these steps exactly:

1. Resolve every signature premise.
2. Extend $\Gamma$ with premises in declaration order.
3. Add the signature goal to the goal stack.
4. Require every signature premise to be repeated in the proof block.
5. Check proof statements sequentially in the proof scope.
6. When `then Q` discharges the current goal, append a proof node and pop the goal.
7. Reject proof completion if nested goals or witness scopes remain.
8. Require one proof object whose conclusion equals the signature goal.

A proof reintroduction matches a signature premise by:

* normalized proposition text;
* binding names alpha-equivalent to signature premise names;
* and no extra fresh witness.

It may bind the premise to a label different from the signature label. A signature premise repeated under a different label creates a proof-fact alias.

A proof may contain more than one `then`, but the final proof object must prove exactly the signature conclusion.

`lemma` elaborates exactly as `theorem`. `corollary` elaborates exactly as `theorem`, but its proof or signature may use only previously declared results unless no later forward reference is part of the declaration collection. Neither changes the trusted inference rules.

## 7. Proof Objects

A proof object is a finite, typed hygienic named kernel term.

Its node kinds are:

* `assume`
* `modus_ponens`
* `excluded_middle`
* `false_elim`
* `implication_intro`
* `and_intro`
* `and_elim`
* `or_intro`
* `or_elim`
* `exists_intro`
* `exists_elim`
* `unique_exists_intro`
* `unique_exists_elim`
* `definite_description`
* `forall_intro`
* `forall_elim`
* `equality_refl`
* `equality_subst`
* `zfc_axiom`
* `axiom`
* `sorry`
* `definition_delta`

Proof objects contain source spans for diagnostics but source spans are non-semantic. The canonical serialization format is JSON. Rechecking parses proof objects but never trusts their source text.

An explicit `sorry;` adds a `sorry` proof-object node. It is equivalent to a named, local trust declaration for the containing proof: verification succeeds only while the trust node is visible, and every exported theorem records the dependency. `sorry` may not be used to satisfy a definition or hidden trusted axiom without appearing in the theorem's trust closure.

Proof objects serialize as UTF-8 JSON. The canonical form is:

```json
{
  "version": 1,
  "root": "proof-node-id",
  "nodes": [
    {
      "id": "proof-node-id",
      "kind": "modus_ponens",
      "inputs": ["assume-id", "implication-id"],
      "conclusion": "Q",
      "payload": {
        "left": "assume-id",
        "right": "implication-id"
      },
      "span": {
        "file": "canonical-source-id",
        "start": 0,
        "end": 1,
        "line": 1,
        "column": 1
      }
    }
  ]
}
```

Only these keys are canonical:

```text
version, root, nodes, id, kind, inputs, conclusion, payload, span
span: file, start, end, line, column
```

Unknown keys are rejected during proof-object rechecking. JSON object keys are ordered lexicographically for hashing. Strings are normalized as UTF-8 NFC. Numbers are decimal integers encoded as JSON strings when used in proof terms.

Each proof-node kind has an exact payload:

```text
assume
  payload: { "assumption": PropositionId }

modus_ponens
  payload: { "left": ProofNodeId, "right": ProofNodeId }

excluded_middle
  payload: { "proposition": PropositionId }

false_elim
  payload: { "proposition": PropositionId }

implication_intro
  payload: { "assumption": PropositionId, "body": ProofNodeId }

and_intro
  payload: { "left": ProofNodeId, "right": ProofNodeId }

and_elim
  payload: { "proof": ProofNodeId, "side": "left" | "right" }

or_intro
  payload: { "proof": ProofNodeId, "side": "left" | "right", "other": PropositionId }

or_elim
  payload: { "disjunction": ProofNodeId, "left_branch": ProofNodeId,
             "right_branch": ProofNodeId, "left_assumption": PropositionId,
             "right_assumption": PropositionId }

exists_intro
  payload: { "witness": TermId, "witness_type": TermId, "body": ProofNodeId }

exists_elim
  payload: { "existential": ProofNodeId, "witness": TermId,
             "witness_property": ProofNodeId, "body": ProofNodeId }

unique_exists_intro
  payload: { "witness": TermId, "membership": ProofNodeId,
             "property": ProofNodeId, "uniqueness": ProofNodeId }

unique_exists_elim
  payload: { "unique_exists": ProofNodeId, "witness": TermId,
             "membership": ProofNodeId, "property": ProofNodeId,
             "uniqueness": ProofNodeId, "body": ProofNodeId }

definite_description
  payload: { "witness": TermId, "description": PropositionId,
             "unique_exists": ProofNodeId, "body": ProofNodeId }

forall_intro
  payload: { "variable": TermId, "type": TermId, "body": ProofNodeId }

forall_elim
  payload: { "universal": ProofNodeId, "term": TermId }

equality_refl
  payload: { "term": TermId }

equality_subst
  payload: { "equality": ProofNodeId, "proposition": PropositionId,
             "occurrence_path": Integer[],
             "source_term": TermId, "replacement_term": TermId }

zfc_axiom
  payload: { "axiom": "zfc_extensionality" | "zfc_pairing" |
             "zfc_union" | "zfc_power_set" | "zfc_separation" |
             "zfc_replacement" | "zfc_infinity" | "zfc_foundation" |
             "zfc_choice", "parameters": TermId[] }

axiom
  payload: { "axiom_id": TrustId }

sorry
  payload: { "sorry_id": TrustId }

definition_delta
  payload: { "definition_id": DeclarationId, "before": TermId,
             "after": TermId }
```

Every theorem stores a canonical hash of:

* the theorem signature,
* the proof object,
* transparent definitions used,
* explicitly declared axioms,
* ZFC foundation version,
* source-format version.

Canonical identifiers use:

```text
TheoremId = sha256(canonical theorem signature + proof-object JSON)
DeclarationId = sha256(canonical resolved declaration JSON)
ModuleId = sha256(canonical module source hash + module dependency list)
TrustId = sha256("axiom:" + canonical declaration ID)
            or sha256("sorry:" + canonical source span + ":" + containing theorem ID)
ZFCFoundationHash = sha256(canonical ZFC formula node table)
```

Named conclusions become kernel facts and may be serialized and reused as theorem nodes.

## 8. Equality and Reduction

The language distinguishes:

* propositional equality, written `=`;
* definitional equality, written `:=` only in declarations;
* logical biconditional, written `<=>`.

Transparent definitions are weak-head normalized while elaborating and checking. Full definitional normalization is allowed but must terminate. Recursive transparent definitions are forbidden.

Kernel equality may substitute any term for a propositionally equal term. Definitional equality may unfold constants and parameterized definitions. Eta expansion of functions is an allowed definitional rule.

Function extensionality is not built into definitional equality. It requires a proof from the relevant ZFC axioms or an explicit theorem.

## 9. Function and Tuple Semantics

An arrow `X -> Y` denotes a total ZFC function with domain $X$ and codomain contained in $Y$. `f : X -> Y` requires `f` to be a function and `domain[f] = X`.

`(X, Y) -> Z` elaborates to `(X × Y) -> Z`. `f[x, y]` elaborates to `f[(x, y)]`. Other multiargument forms are rejected unless a tuple type is explicitly declared.

Functions are applied with brackets. Bracket application is total only if the argument belongs to the domain. For `f[x]`, the checker requires `x : domain[f]`.

Partial functions are not first-class in the core. An operation outside the domain must use a proposition, a precondition, or an explicit `option` or relation defined in ZFC.

Lambda terms use `lambda x : A { E }`. They elaborate to a ZFC function with domain $A$ and rule $x \mapsto E$. The binder is a fresh local variable, `A` must be a set, and every `E[x]` result must have the declared codomain.

Set comprehensions use `{ x : A | P[x] }`. They elaborate to ZFC separation:

```text
{ x : A | P[x] } = { x : A : P[x] }
```

## 10. Module and `use` Semantics

A module is a Python-style dotted namespace backed by source files.

* `algebra.brk` declares the `algebra` module.
* `algebra/groups.brk` declares the `algebra.groups` module.
* The checked package may provide an optional package index, but nested module directories require no module declaration block.
* Every declaration in a loaded module is accessible to import.

Python-inspired imports are supported:

```brk
use algebra;
use algebra.groups;
use algebra.groups.Group;
use algebra.groups.Group as AbstractGroup;
```

`use module.path;` makes the module accessible through its dotted name. `use module.path.Name;` imports `Name` into the local scope. `as` renames the final module or declaration.

There are no implicit global imports except `Set`, `Prop`, `true`, `false`, core propositions, and built-in ZFC notation.

Modules are hermetic: source identity and a locked dependency set determine exported proof objects. Reproducible checking ignores wall-clock metadata.

## 11. Structures

### Structure declaration

```text
define name[parameters] : Structure[operation] { requirement* }
```

elaborates to a predicate:

```text
name(parameters, operation, instance) <=> conjunction(requirement*)
```

Each requirement is included in the predicate. `as label` splits the requirement into a named conjunct, making `instance.label` available.

A named structure is not a proposition by itself. `S : Group[*]` means `S` satisfies the elaborated Group predicate with operation `*`, without introducing notation. `S : Group[infixl 50 *]` supplies the same operation and makes `*` available with that fixity in the containing scope.

### Bundled and unbundled forms

* `suppose G : Group[infixl 50 +]` binds `+` with its local fixity and unfolds the requirements.
* `suppose G : Group` bundles the operation and fields in `G`; its operation is referenced as `G.(*)`.
* `let infixl 50 * = G.(*);` is a checked local alias for a bundled operation.

### Named axioms

`G.label` denotes the proof or proposition component for `label`, not an arbitrary object. It is usable only after `G : Structure` or after the structure proof is discharged.

### Proving structures

A theorem proving `S : Structure[op]` must prove every requirement conjunction. The proof may cite the structure name with `by StructureName`; this applies only the already-checked predicate elaboration and not any hidden inference.

## 12. Enum and Record Elaboration

### `enum`

`enum` builds a finite ZFC set from the listed constants.

The elaborator emits:

* one declaration for each listed constant;
* pairwise `!=` facts;
* membership facts for each constant;
* an exhaustive disjunction for arbitrary members.

Exhaustiveness is justified by the finite-set construction or a proof involving ZFC separation and pairing.

### `struct`

`struct` desugars to a ZFC record set and one projection function per field.

The elaborator emits:

* field type requirements;
* projection functions;
* construction and elimination axioms;
* uniqueness of field values;
* a dependent field lookup rule for dot notation.

Positional record construction is rejected. Every field must be constructed explicitly. Record defaults are not part of the core and require a future declaration with a separate elaboration rule.

## 13. Classical Logic

Bourbaki's trusted core is classical.

It includes:

* law of excluded middle;
* double-negation elimination;
* contradiction elimination;
* ZFC Choice;
* classical existential elimination.

Constructive separation is not assumed. `not P` means `P => false`.

The witness `let x : A by E` is classical in the sense that it may eliminate an existential according to the kernel elimination rule. It may not export facts that depend on the witness outside the witness scope.

## 14. Proof Checking

Bourbaki is a proof checker, not an automated proof system. It does not synthesize proof steps, search for witnesses, perform tactic search, or infer a theorem.

The language server must provide only observation and navigation features derived from successful or partial checking. It must not rewrite source, complete proofs, invent witnesses, or accept an incomplete proof without reporting its trust status.

Every `then` assertion must be checked directly against the active context. Optional editor features may display the current proof goal or source locations, but goal inspection is not a language construct and cannot affect verification.

Transparent definitions may be unfolded by the checker. The kernel does not perform rewriting, conjecturing, unification, or proof search. Rewriting by a proved equality requires an explicit proof step or an axiom theorem.

The standard library may provide contradiction, excluded-middle, case, and induction principles as `axiom theorem` declarations. Case analysis is expressed with supposition scopes:

```brk
suppose P {
    then Q;
}
suppose not P {
    then Q;
}
```

## 15. Local Definitions and Helper Lemmas

Local symbols are introduced with `let`. Local names, witnesses, equalities, and operator aliases are scoped to the current block. Operator fixities are inherited by nested statement blocks and disappear when their declaring block ends; a nested block may shadow an inherited fixity without changing the parent.

A helper theorem is declared normally as `lemma`:

```brk
lemma helper_name {
    suppose ...;
    then ...;
} proof {
    ...
}
```

Lemma declarations have the same proof requirements and kernel semantics as theorem declarations. The language does not add a separate tactic or helper-proof mechanism.

Unique-element selection uses `the` or `exists!`.

* `exists!` is a proposition that may be assumed or proved.
* `the x : A { P } by E` introduces the checked definite witness.
* `let x = the y : A { P } by E` binds the definite witness to a local alias.

## 16. Diagnostics

The checker emits stable diagnostic codes:

* `B0001` undefined identifier
* `B0002` reserved-word misuse
* `B0003` name collision
* `B0004` namespace mismatch
* `B0005` captured or shadowed variable
* `B0006` scope escape
* `B0007` invalid existential witness
* `B0008` non-derivable `then`
* `B0009` unresolved metavariable
* `B0010` incomplete proof
* `B0011` signature-premise mismatch
* `B0012` invalid transparent definition
* `B0013` recursive transparent definition
* `B0014` invalid structure proof
* `B0015` missing structure requirement
* `B0016` invalid enum exhaustiveness
* `B0017` invalid record field
* `B0018` unresolved or ambiguous custom operator
* `B0019` operator redeclaration
* `B0020` function argument outside domain
* `B0021` unproved placeholder or unresolved `sorry`
* `B0022` uniqueness proof missing
* `B0023` cyclic declaration or proof dependency
* `B0024` unknown or unavailable `by` source
* `B0025` untrusted proof object
* `B0026` invalid definite description

Diagnostics include source location, primary and secondary spans, a concise reason, and a replacement suggestion where a local repair is unambiguous.

Diagnostics serialize as:

```json
{
  "code": "B0008",
  "severity": "error",
  "message": "Q does not follow from the active context",
  "primary": {
    "file": "canonical-source-id",
    "start": 0,
    "end": 1,
    "line": 1,
    "column": 1
  },
  "secondary": [],
  "suggestion": null
}
```

Severities are `error`, `warning`, and `info`. `suggestion` is a string or `null`. `secondary` contains the same source-span shape. Diagnostics are sorted by file, start, end, code, and message.

## 17. Language Server

The Bourbaki language server exposes checked source information through a standard language-server protocol interface. It must share the parser, resolver, elaborator, kernel, diagnostics, and proof cache with the CLI.

The initial server features are:

* document synchronization;
* publish diagnostics;
* hover for declarations, types, propositions, and proof facts;
* completion for visible names, labels, operators, modules, and imports;
* go-to-definition;
* find references;
* document symbols;
* semantic highlighting for declarations, variables, operators, hypotheses, and proof labels;
* incremental document and dependency rechecking.

The server may also expose proof-state information for editors:

* the active context;
* the current theorem goal;
* hypotheses in scope;
* witness scopes;
* trust dependencies;
* `sorry` locations and exported trust status.

These views are observational. The server must not synthesize proof text or mark a proof complete unless the kernel has checked every required step.

The server must be able to operate incrementally, but an editor recheck must produce the same proof objects and trust closure as `bourbaki check`.

## 18. Command Line

The normative command surface is:

```text
bourbaki check [paths...]
bourbaki build [paths...]
bourbaki lsp
bourbaki fmt [paths...]
bourbaki doc [paths...]
bourbaki clean
bourbaki trust [paths...]
bourbaki axioms [paths...]
bourbaki show proof <name>
bourbaki cache status
```

`check` verifies source and proof objects. `build` verifies and writes canonical verification artifacts. `lsp` starts the language server over stdio. `fmt` only normalizes source formatting. `doc` generates documentation. `clean` removes cache state.

`trust` and `axioms` report trust dependencies. `show proof` displays a kernel-checked proof object. `cache status` reports cache validity without changing proof meaning.

`build` writes canonical artifacts under `target/bourbaki/`:

```text
target/bourbaki/manifest.json
target/bourbaki/modules/<dotted-module-path>.json
target/bourbaki/proofs/<theorem-id>.json
target/bourbaki/trust.json
```

`manifest.json` lists source hashes and module hashes. Module JSON lists resolved declarations. Proof JSON uses the canonical proof-object format. `trust.json` lists all trust nodes required by exported proofs.

No command may prove, synthesize, or accept a theorem on behalf of the user. `build` and cache operations must preserve the trust closure of every proof.

## 19. Source and Dependency Metadata

Every source file has:

* canonical source hash;
* source-language format version;
* Bourbaki compiler/kernel version;
* declaration span table;
* proof dependency closure;
* trust closure;
* exact module lock set.

Every theorem and proof block records:

* all axioms used;
* all named theorems used;
* all transparent definitions used;
* ZFC foundation version;
* proof-object canonical hash;
* source location;
* verification status.

Wall-clock timestamps and cache hits are not proof metadata. Incremental checking must produce the same canonical proof object and trust closure from the same source and dependencies.

Cache records serialize as:

```json
{
  "version": 1,
  "source_hash": "sha256-hex",
  "source_format_version": 1,
  "kernel_version": "semantic-version",
  "zfc_foundation_hash": "sha256-hex",
  "module_dependencies": ["canonical-module-id"],
  "proof_hashes": ["sha256-hex"],
  "trust_closure": ["axiom-id", "sorry-id"],
  "diagnostics": [],
  "status": "verified"
}
```

Statuses are `verified`, `incomplete`, `invalid`, and `stale`. A cache entry with `verified` status is checked again by the kernel before it is accepted after source or dependency changes.

## 20. Implementation Order

The first kernel milestone should proceed in this order:

1. Lexer and parser
2. Name-resolution and scope tables
3. Core proposition and ZFC term types
4. Kernel proof objects and elaboration
5. Declaration checking
6. Natural-deduction rules
7. Transparent and specification definitions
8. Diagnostics and source spans
9. Canonical serialization and verification cache
10. Language server using the shared kernel and cache

Enum, record, and structure elaboration is post-milestone work. It must lower to the same core and proof objects rather than extend the trusted kernel.
