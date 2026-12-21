# Complete Language Specification

This chapter defines the normative surface syntax, elaboration rules, proof objects, diagnostics, and implementation boundaries of Bourbaki. The [formal core](./core.md) is authoritative for meaning.

## 1. Lexical Syntax

Identifiers start with a Unicode alphabetic character or `_`, then continue with Unicode alphanumeric characters, `_`, or `'`. Symbolic operators are maximal runs of `operator_char` characters. A comment opener `//` terminates an operator run and begins a comment. The exact spellings `:=`, `=>`, `<=>`, and `|` are reserved rather than custom operators; `|` separates a set builder's binder or domain from its predicate. Other symbolic spellings, including `=`, `!=`, `:`, `!:`, and `->`, are operators; the latter five have predefined fixities.

`:=` is reserved for future imperative assignment. Assignment is not part of the current grammar.

An identifier enclosed in backticks is an operator token: `` `subset` `` produces `Operator("subset")`. The contents must be exactly one valid, non-reserved identifier; empty, malformed, reserved-word, and unterminated forms are lexical errors. Backticks are not part of the spelling. A bare `subset` remains an identifier.

Whitespace is insignificant except inside strings and comments. Comments begin with `//` and continue to the end of the line.
Source files are limited to `u32::MAX - 1` Unicode scalar values so zero-based offsets and one-based line and column positions fit in `u32`; exceeding this limit is a lexical error.

Reserved words cannot be identifiers:

```text
import, as, infix, infixl, infixr, prefix, postfix, the, sorry,
define, axiom, theorem, lemma, corollary, proof,
suppose, fix, let, let!, then, with, by,
forall, exists, exists!, and, or, not,
Prop, Set, true, false,
enum, struct, lambda, if, else, while, for, return, break, continue
```

Numeric literals are base-10 numerals with an optional fractional part. If the decimal point is present, it must have at least one digit on each side; exponent notation is not supported. A trailing or leading decimal point is a separate `Dot` token; for example, `7.` is `Number("7")` followed by `Dot`, and `.5` is `Dot` followed by `Number("5")`. Other constants must be declared or defined.

## 2. Concrete Grammar

Square brackets denote an optional part, `*` means zero or more repetitions, `+` means one or more repetitions, and `|` separates alternatives. The operator expression production is a structural outline; active fixities determine its parse as described below.

```text
file ::= declaration*
declaration ::= import | define | theorem | proof | axiom

identifier ::= (UnicodeAlphabetic | "_") (UnicodeAlphanumeric | "_" | "'")*
operator ::= symbolic_operator | "`" identifier "`"
symbolic_operator ::= operator_char+
operator_char ::= "+" | "-" | "*" | "/" | "%" | "^" | "&" | "|" | "~"
                | "@" | "$" | "?" | "<" | ">" | "!" | "=" | ":" | "#"
                | "\\"
string ::= '"' string_char* '"'
string_char ::= UnicodeExceptQuoteAndBackslash | '\\"' | "\\\\" | "\\n" | "\\r" | "\\t"
number ::= ASCII_DIGIT+ ["." ASCII_DIGIT+]
preset ::= "true" | "false" | "Set" | "Prop"
literal ::= number | string | preset

integer ::= ASCII_DIGIT+

path_ids ::= path_id ("," path_id)*
path_id ::= identifier ("." identifier)*

import ::= "import" (path_id ["as" identifier]
    | path_id "." "(" [fixity_annotation] operator ")" ["as" fixity_annotation introduced_operator]) ";"
define ::= "define" introduced_symbol ":" identifier ["[" introduced_symbols "]"] "{" statement* "}"
    | "define" infixed_symbols ["with" expression] ["as" identifier] ["by" path_ids] ";"
theorem ::= ("theorem" | "lemma" | "corollary") identifier
    "{" statement* "}" ["proof" "{" statement* "}"]
proof ::= "proof" path_id "{" statement* "}"
axiom ::= "axiom" (theorem | define)

infixed_symbols ::= introduced_symbols [infix_operator expression]
introduced_symbols ::= introduced_symbol ("," introduced_symbol)*
introduced_symbol ::= identifier | [fixity_annotation] introduced_operator
introduced_operator ::= "(" operator ")"
fixity_annotation ::= ("infix" | "infixl" | "infixr" | "prefix" | "postfix") [integer]
operator_form ::= "prefix" | "infix" | "postfix"

statement ::= "suppose" expression ["as" identifier] (";" | "{" statement* "}")
    | "fix" infixed_symbols ["with" expression] ["as" identifier] (";" | "{" statement* "}")
    | ("let" | "let!") infixed_symbols ["with" expression] ["as" identifier] ["by" path_ids] (";" | "{" statement* "}")
    | "then" expression ["as" identifier] ["by" path_ids] ";"
    | "sorry" ";"

quantifier ::= "forall" | "exists" | "exists!"

expressions ::= expression ("," expression)* [","]
expression ::= implication ["<=>" implication]
implication ::= disjunction ["=>" implication]
disjunction ::= conjunction ("or" conjunction)*
conjunction ::= negation ("and" negation)*
negation ::= "not" negation | quantification | lambda | operator_expr
quantification ::= quantifier introduced_symbols binder_body
lambda ::= "lambda" identifier ":" expression binder_body
binder_body ::= "{" expression "}" | "." expression
operator_expr ::= prefix_operator* operator_operand
    (postfix_operator | infix_operator prefix_operator* operator_operand)*
operator_operand ::= juxtaposition | set_list | set_build
juxtaposition ::= preatom+
preatom ::= atom ("[" expressions "]" | "." atom)*
atom ::= identifier | literal | "(" [operator_form] operator ")" | "(" expression ")" | tuple
set_build ::= "{" identifier [":" expression] "|" expression "}"
set_list ::= "{" "}" | "{" expressions "}"
tuple ::= "(" ")" | "(" expression "," ")" | "(" (expression ",")+ expression [","] ")"
```

`symbolic_operator` excludes the exact reserved spellings `:=`, `=>`, `<=>`, and `|`; an `introduced_operator` additionally excludes `=`, `!=`, `:`, `!:`, and `->` inside its parentheses. `prefix_operator`, `infix_operator`, and `postfix_operator` are operators with the corresponding active fixity; their positions and grouping are resolved using precedence climbing. `=`, `!=`, `:`, and `!:` are built-in non-associative infix operators at precedence 20; `->` is a built-in right-associative infix operator at precedence 30. Their meanings and fixities cannot be rebound, but they may be used as operator values, such as `(=)` or `(infix ->)`. Other operators used in prefix, infix, or postfix position require a local fixity. Larger precedence values bind more tightly. `and` and `or` associate left, `=>` associates right, and `<=>` is non-associative; a chain of `<=>` needs parentheses. `=>` binds more tightly than `<=>`.

Application and member access are suffixes applied from left to right, so `a.b[c]` means `(a.b)[c]`. Set literals and builders are operator operands but not juxtaposition atoms; write `f ({x})` rather than `f {x}`. Similarly, juxtaposition after a postfix operator requires parentheses, as in `(a !) b`.

The body of a dot-form quantifier or lambda extends as far right as the enclosing expression permits. For example, `forall x. P[x] => Q` quantifies the implication; write `(forall x. P[x]) => Q` to put the implication outside the quantifier.

For lambdas, the braced form takes precedence when a complete domain is followed by a braced body, preserving `lambda x : A.B { x }`. Otherwise, the first dot outside parentheses, brackets, and braces separates a dot-form lambda's domain from its body. Parenthesize dotted domains, as in `lambda x : (A.B). x`. Because decimals are single tokens, a numeric domain followed by a numeric body needs whitespace, as in `lambda x : 1. 5`.

The lexer recognizes `exists!` and `let!` before scanning an identifier, including when another identifier character follows. Application arguments are nonempty; set literals may be empty; tuples may have zero or one element. Arguments, set elements, and tuple elements are expressions. Declaration brackets contain introduced symbols, not shared conditions. An application uses an operator value such as `f[(+)]` or `f[(infix +)]`, not an operator introduction such as `f[infix (+)]`.

## 2A. Lexical and AST Contract

The lexer skips comments. It emits `:` and the reserved spellings `:=`, `=>`, `<=>`, and `|` as dedicated tokens; other symbolic operators, including those with predefined fixities, use `Operator`. String escapes are limited to `\"`, `\\`, `\n`, `\r`, and `\t`; any other escape is a lexical error. Raw CRLF inside a string is preserved as the two characters `\r\n`, while counting as one line break for source positions.

The parser produces a unified expression AST, with distinct declarations for uses, structures, definitions, theorems, standalone proofs, and axiom wrappers. Statements represent `suppose`, `fix`, `let`, `then`, and `sorry`; optional statement bodies distinguish scoped from flat introductions. `let!` retains a uniqueness marker, and `exists!` retains its grouped binders. Their uniqueness conditions are elaborated after name resolution.

The parser represents a shared infix condition over multiple symbols with one right-hand side and combines it with `with`, using `true` when neither is present. Its meaning is the conjunction of the condition applied to each symbol; later elaboration must preserve binding hygiene and avoid duplicating the right-hand side in the representation. It lowers `not P` to `P => false`, grouped ordinary quantifiers to nested binders, and a multiargument application to an application to a tuple. It retains `P <=> Q` as a biconditional node to avoid exponential growth from repeatedly copying nested operands; its meaning is `(P => Q) and (Q => P)`. Introduced operator fixities are notation metadata; a parenthesized operator introduces a symbol in a declaration and denotes a value in an expression. The AST retains an explicit operator-value form when given, including for values generated from introduced operators.

The parser reports `NestingLimitExceeded` for inputs exceeding its resource limits. It allows at most 56 active recursive parse entries and an expression-tree depth of 128; different constructs can consume these limits at different rates.

Each syntax node has a file-local `NodeId` and a `SourceSpan`. Character offsets are Unicode scalar-value offsets, not UTF-8 byte offsets. Lines and columns start at 1, and spans use half-open character offsets. These parser IDs are not canonical proof identifiers.

## 3. Operator Precedence

Juxtaposition is parsed before declared operators and forms a `Juxtaposition` expression. It denotes the in-scope infix operator `*`: `a b` applies the same operator as `a * b`. Name resolution records that operator and rejects juxtaposition if no infix `*` is in scope. Juxtaposition itself needs no active fixity declaration, because its grouping is fixed; spelling the operator explicitly still requires an active fixity. Its operands and result are type-checked during elaboration.

Equal-precedence infix operators associate left for `infixl` and right for `infixr`. Non-associative or mixed-associativity chains at the same precedence require parentheses. Prefix and postfix operators bind at their declared precedence.

Using a custom operator without an active local fixity is an error. A fixity declared later in the block does not apply retroactively. A spelling may have one prefix and one infix or postfix form in a scope, but not both infix and postfix forms there. Duplicate forms are errors. Nested scopes may shadow either the prefix form or the infix/postfix form independently; an inner infix or postfix form hides the outer infix or postfix form. Custom fixity precedences are integers from 1 through 199, with a default of non-associative infix at precedence 50.

The default custom precedence is higher than that of the built-ins: with `infixl (*)`, `a * b = c` groups as `(a * b) = c`. The arrow binds more tightly than membership, so `f : A -> B` groups as `f : (A -> B)`. A custom operator can deliberately be assigned a lower precedence.

The same spelling may denote distinct prefix and infix operators:

```brk
fix prefix 70 (-), infixl 50 (-);
then -a - b;
then F[(prefix -), (infix -)];
```

`(prefix -)`, `(infix -)`, and `(postfix -)` select forms as values; they do not introduce operators or declare fixities. An unannotated value such as `(-)` is valid only when name resolution identifies one operator. Name resolution must reject an ambiguous unannotated value; the parser preserves it unresolved and does not yet perform that check.

Bracket syntax denotes function application. A `fix`, `let`, or `let!` introduction may declare an operator, including a condition on it:

```brk
fix infixl 50 (*);
fix infix 50 (~~) with P[(~~)];
fix prefix 70 (!);
fix postfix 80 (?);
```

An operator alias can be expressed by equality:

```brk
let infixl (*) with (*) = G.(*);
```

Structure declaration parameters carry their fixities into the body:

```brk
define G : Group[infixl 50 (*)] {
    ...
}
```

An introduced operator's fixity applies in its shared condition and `with` expression, and in its scoped body or the remainder of its enclosing scope for a flat introduction. An operator defined at module level, including as a structure, has its fixity from its declaration onward in that module. Quantifier fixities are local to the quantifier body. Nested statement blocks may shadow fixities and do not export them. Neither attached nor standalone proofs inherit fixities from a theorem signature. An operator import introduces its inherited or overridden fixity from the import onward; importing a module alone does not.

## 4. Binding and Scope

Bourbaki has lexical scope.

* Every declaration is accessible.
* Modules are named by dotted paths.
* `import module.path;` makes the top module available for qualified access.
* `import module.path.Name;` imports `Name` into the local scope.
* `import module.path.Name as Alias;` imports `Name` under `Alias`.
* `import module.path.(+);` imports an operator and its exported fixities.
* `import module.path.(+) as infixl 50 (+);` imports it with a local fixity override.
* A theorem signature is a scope containing every signature premise and the goal.
* Attached and standalone proofs start without the theorem signature's suppositions or fixities.
* `suppose P { ... }` introduces $P$ only inside the block and adds $P => Q$ outside if $Q$ is proved.
* Flat `fix`, `let`, and `let!` names are visible to the end of the current block; scoped introductions are visible only inside their bodies.
* Quantifier variables shadow outer variables only when explicitly scoped; otherwise their names must be unique in the quantifier body.
* Witness variables escape neither the block nor a conclusion that mentions them.
* Introduced operator fixities are local to their introduction scope.

Declaration collection precedes name resolution. Except for the corollary restriction below, forward references to later declarations are permitted only when declaration collection has completed and the dependency graph is acyclic. Forward references that create a cycle are rejected with `B0023`.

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

Quantified names in `forall x, y { P }` bind in the same scope and denote nested universal quantifiers. `suppose` accepts propositions, not a declaration list: its names must already be declared, for example by `fix P : Prop;`.

### `fix` and `let`

`fix x with P[x];` introduces an arbitrary name under a hypothetical condition. `let x with P[x];` introduces a witness and requires a derivation of `exists x { P[x] }`. Multiple names in a `let` require existence of a tuple satisfying the joint condition. Witnesses are subject to existential-elimination scope restrictions. A shared infix condition is distributed over the names: `fix x, y : A with P[x, y];` has condition `x : A and y : A and P[x, y]`.

The implicit condition of an introduction without an infix condition or `with` clause is `true`. A label names the combined condition. A `let` may cite multiple sources; without `by`, the active context may be used.

### `exists!` and `let!`

`exists! x { P[x] }` means that exactly one value satisfies $P$:

```brk
exists x {
    P[x] and forall y {
        P[y] => y = x
    }
}
```

It is a proposition sugar and may appear in `suppose`, `then`, theorem signatures, or proof contexts. Its expansion is performed after name resolution so the additional binder can be fresh.

`let! x with P[x] by E;` introduces a definite witness. The evidence must prove `exists! x { P[x] }`; `by` is optional when the active context supplies the evidence. Multiple introduced names require a unique tuple satisfying the joint proposition. `let! x;` has condition `true` and therefore requires unique existence for that condition.

```brk
let! x : A with P[x] by uniqueness;
then P[x];
```

An `as` label names the resulting combined condition.

### `then`

`then Q as L by H;` elaborates in the following order:

1. Parse and type-check $Q$.
2. If `H` is supplied, restrict derivation to named facts or theorems in $\Gamma$.
3. Use only the trusted kernel and selected definitional reductions.
4. Add $Q$ to $\Gamma$.
5. Bind $L$ to $Q$, if supplied.

Uncited `then Q` may use all facts in $\Gamma$, but every derivation must terminate in a kernel proof object.

`by` accepts one or more qualified sources:

```text
then Q by H;
then Q as L by H, library.rule;
```

A source name resolves to a proof fact in $\Gamma$, a theorem proof object, or a structure predicate as described in Section 11. It may not resolve to an arbitrary definition, element, witness name, or operator alias. The kernel first verifies that the cited object has the exact conclusion required by $Q$, or is an applicable implication/rule source with one kernel elimination step.

`then Q by H` performs no implicit multi-step search. It may apply at most:

* one exact fact lookup;
* one named implication elimination;
* one definitional normalization;
* conjunction eliminations explicitly encoded in the named theorem shape.

### `define`

An ordinary definition may introduce no unproved proposition. Transparent definitions add definitional equalities. Specification definitions add predicates and named requirement components.

### `axiom define`

`axiom define` may introduce only a primitive constant or primitive function signature. It is not used for propositions. It extends the trusted assumption set with the declaration signature.

For a previously defined set `Natural`:

```brk
axiom define successor : Natural -> Natural;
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

`lemma` elaborates exactly as `theorem`. `corollary` has the same proof semantics, but its proof and signature may cite only previously declared results: earlier declarations in its own module or results in its module's transitive imports. This also applies to standalone proofs in another module. Neither changes the trusted inference rules.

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
* definitional equality, introduced by transparent definitions;
* logical biconditional, written `<=>`.

Transparent definitions are weak-head normalized while elaborating and checking. Full definitional normalization is allowed but must terminate. Recursive transparent definitions are forbidden.

Kernel equality may substitute any term for a propositionally equal term. Definitional equality may unfold constants and parameterized definitions. Eta expansion of functions is an allowed definitional rule.

Function extensionality is not built into definitional equality. It requires a proof from the relevant ZFC axioms or an explicit theorem.

## 9. Function and Tuple Semantics

An arrow `X -> Y` denotes a total ZFC function with domain $X$ and codomain contained in $Y$. `f : X -> Y` requires `f` to be a function and `domain[f] = X`.

`(X, Y) -> Z` elaborates to `(X × Y) -> Z`. `f[x, y]` elaborates to `f[(x, y)]`. Other multiargument forms are rejected unless a tuple type is explicitly declared.

Functions are applied with brackets. Bracket application is total only if the argument belongs to the domain. For `f[x]`, the checker requires `x : domain[f]`.

Partial functions are not first-class in the core. An operation outside the domain must use a proposition, a precondition, or an explicit `option` or relation defined in ZFC.

Lambda terms use `lambda x : A { E }` or `lambda x : A. E`. They elaborate to a ZFC function with domain $A$ and rule $x \mapsto E$. The binder is a fresh local variable, `A` must be a set, and every `E[x]` result must have the declared codomain.

Set comprehensions use `{ x : A | P[x] }`. They elaborate to ZFC separation:

```text
{ x : A | P[x] } = { x : A : P[x] }
```

## 10. Module and `import` Semantics

A module is a Python-style dotted namespace backed by source files.

* `algebra.brk` declares the `algebra` module.
* `algebra/groups.brk` declares the `algebra.groups` module.
* The checked package may provide an optional package index, but nested module directories require no module declaration block.
* Every declaration in a loaded module is accessible to import.

Python-inspired imports are supported:

```brk
import algebra;
import algebra.groups;
import algebra.groups.Group;
import algebra.groups.Group as AbstractGroup;
import algebra.groups.(+);
import algebra.groups.(*) as infixl 50 (*);
import algebra.groups.(infix -) as infixl 50 (~);
```

`import module.path;` makes the module accessible through its dotted name. `import module.path.Name;` imports `Name` into the local scope. `as` renames the final module or declaration.

For an unaliased module import, existing ancestor modules are loaded and available for qualified access; missing ancestor source files do not prevent access to the imported module. Loaded ancestors participate in module dependency and cycle checks.

If an import path or any of its module prefixes names both a module namespace and a declaration, it is ambiguous, including when the namespace has no source file of its own. An operator import without a source form selector imports all exported forms and their fixities. A selector such as `(prefix -)`, `(infix -)`, or `(postfix -)` imports only that form. For compatibility, `infixl`, `infixr`, and a precedence in the source selector are accepted but select only the form; they do not override the exported fixity.

An `as` clause supplies a local fixity and may also rename the operator. If the source exports multiple forms, an override requires a source form selector. The override must preserve the selected form. Unannotated operator values remain ambiguous when multiple forms are visible.

Module and declaration paths are resolved before elaboration. Lookup of fields on values, including proof paths such as `instance.law`, is deferred until the instance's type and structure or record members are known; the base name is still resolved immediately. Once a member is identified, elaboration must validate it and enforce any resulting dependency-cycle and corollary-order restrictions.

There are no implicit global imports except `Set`, `Prop`, `true`, `false`, core propositions, and built-in ZFC notation.

Modules are hermetic: source identity and a locked dependency set determine exported proof objects. Reproducible checking ignores wall-clock metadata.

## 11. Structures

### Structure declaration

```text
define instance : Structure[introduced_operations] { requirement* }
```

introduces its operation parameters for the declaration body and describes a predicate whose requirements are the stated conjunction. `as label` names a requirement, making `instance.label` available for a verified instance.

A named structure is not a proposition by itself. An application such as `S : Group[(*)]` uses an existing operator value; it does not introduce `*` or declare its fixity.

### Bundled and unbundled forms

* `let infixl 50 (+); fix G; suppose G : Group[(+)];` introduces `+` and `G` first, then asserts the unbundled structure requirements for that operator.
* `fix G; suppose G : Group;` bundles the operation and fields in `G`; its operation is referenced as `G.(*)`.
* `let infixl 50 (*) with (*) = G.(*);` is a checked local alias for a bundled operation.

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

The witness `let x with x : A;` eliminates an established existential according to the kernel elimination rule, whether the evidence is cited with `by` or obtained from the active context. It may not export facts that depend on the witness outside the witness scope.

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

Local symbols are introduced with `let` or `let!`. Local names, witnesses, equalities, and operator aliases are scoped to the current block. Operator fixities are inherited by nested statement blocks and disappear when their declaring block ends; a nested block may shadow an inherited fixity without changing the parent.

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

Unique-element selection uses `let!` and `exists!`.

* `exists!` is a proposition that may be assumed or proved.
* `let! x : A with P[x] by E;` introduces the checked definite witness.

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
