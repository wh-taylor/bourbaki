# Implementation Plan

This plan describes the first kernel-only compiler. It includes language-server support as a consumer of the same parser and kernel.

The normative syntax and semantics live in [Complete Language Specification](./specification.md) and [Formal Core](./core.md). This plan intentionally describes implementation order and acceptance criteria rather than restating those rules.

## 1. Implementation Goals

The initial implementation must:

* read `.brk` source files;
* tokenize Unicode identifiers and symbolic operators;
* parse the proposition, term, declaration, and proof subset;
* resolve names and lexical scopes;
* elaborate surface syntax into the formal core;
* construct and check hygienic named proof objects;
* verify ZFC, axiom-theorem, axiom-define, and `sorry` dependencies;
* emit Rust-style text diagnostics with stable `B` codes;
* provide `bourbaki check [paths...]`;
* cache successful verification and proof metadata in JSON;
* expose the same diagnostics and proof-state data through an LSP server.

The kernel milestone includes the language-server library boundary, but not proof automation. A server executable may be delivered after the kernel and cache reach stable behavior.

## 2. Selected Technology

* Language: Rust
* Parser: hand-written recursive-descent parser
* AST: hygienic named syntax and proof terms
* Source locations: character offset, line, and UTF-8 column
* Proof cache: canonical JSON
* Module layout: dotted paths mapped to `name.brk` files and package directories
* CLI: `bourbaki check [paths...]`
* Server: language-server protocol over stdio

## 3. Repository Layout

The implementation should establish these modules:

```text
src/
  main.rs
  cli/
  lsp/
  syntax/
    lexer.rs
    token.rs
    parser.rs
    ast.rs
  resolution/
    names.rs
    scopes.rs
    modules.rs
  core/
    term.rs
    proposition.rs
    context.rs
    kernel.rs
  elaboration/
    declarations.rs
    proofs.rs
    definitions.rs
    quantifiers.rs
  diagnostics/
  cache/
  trust/
tests/
  corpus/
  fixtures/
```

The parser must not depend on the kernel. Name resolution must not depend on proof derivation. Elaboration and kernel checking may depend on AST and resolved names.

## 4. Phase A: Source and AST

### Deliverables

* Unicode lexer
* Character-offset source positions
* Reserved-word classification
* Number, identifier, operator, string, comment, and delimiter tokens
* AST nodes for declarations, propositions, terms, proof statements, and modules
* Deterministic parser diagnostics

### Parser Rules

The parser should use:

* recursive descent;
* explicit precedence climbing for operators;
* separate parsers for propositions and terms;
* local operator tables populated during parsing;
* backtracking only for disambiguation that is explicitly bounded;
* bounded parse and expression-tree depth, with a nesting-limit diagnostic;
* a single shared right-hand side for multi-symbol infix conditions;
* no automatic proof inference.

### Operator Syntax

Implement:

```brk
let infixl 50 (*) with P[(*)];
let infixr 50 (^) with P[(^)];
let infix 50 (~~) with P[(~~)];
let prefix 70 (!) with P[(!)];
let postfix 80 (?) with P[(?)];
```

Use `infixl` for left-associative operators, `infixr` for right-associative operators, and `infix` for non-associative operators.

Fixities are lexical: module-level operator declarations apply from their declaration onward in that module. Structure declaration parameters such as `define G : Group[infixl 50 (*)] { ... }` introduce fixities for the body; `fix`, `let`, `let!`, and quantifiers can also introduce operators. A structure application such as `Group[(*)]` uses an existing operator value and introduces no fixity. A spelling may have both a prefix and an infix or postfix form, but not infix and postfix in the same scope. Nested scopes may shadow the prefix and infix/postfix forms independently, and nested fixities do not escape their scope. Operator imports install inherited fixities locally, or the fixity supplied in an `as` override; module imports do not install fixities. A custom operator used without an active fixity is an error. An unannotated introduced operator defaults to non-associative infix at precedence 50; an annotation without precedence defaults to 50.

The built-in operators `=`, `!=`, `:`, `!:`, and `->` have fixed meanings and fixities and cannot be introduced or rebound. Comparisons use non-associative precedence 20; `->` uses right-associative precedence 30. They remain available as operator values.

Operator values can select a form explicitly, as in `(prefix -)` or `(infix -)`. Name resolution must reject an unannotated value such as `(-)` if it remains ambiguous; the parser retains it unresolved.

Juxtaposition binds more tightly than declared operators and resolves to the in-scope infix `*`; it is rejected if that operator is unavailable.

### Acceptance Criteria

* all documented reserved words lex correctly;
* malformed Unicode and unterminated comments produce diagnostics;
* precedence trees match the fixed and declared precedence rules;
* using a custom operator before its fixity declaration is rejected;
* exact reserved operator spellings cannot receive fixity declarations, while other runs such as `==` can;
* built-in operator spellings cannot be rebound, including in nested scopes or quantifiers;
* structure declaration parameter fixities are active in the declaration body, while applications do not introduce fixities;
* nested blocks inherit fixities, support local shadowing, and do not leak shadowed fixities;
* bracket application accepts any `atom_term` as its function and cannot be parsed as multiplication;
* the parser preserves source spans.

## 5. Phase B: Names and Modules

### Deliverables

* declaration collection;
* lexical scope tables;
* five namespaces for terms, operators, proof facts, labels, and modules;
* `import` dotted paths and aliases;
* cycle detection.

### Module Rules

Resolve external modules as follows:

* `algebra.brk` maps to module `algebra`;
* `algebra/groups.brk` maps to module `algebra.groups`;
* `import algebra.groups;` loads `algebra/groups.brk`;
* `import algebra.groups.Group;` imports `Group` into the local scope;
* `import algebra.groups.Group as G;` binds the imported declaration as `G`.
* `import algebra.groups.(*);` imports an operator with its exported fixity;
* `import algebra.groups.(*) as infixl 50 (*);` overrides the imported fixity locally.

The library exposes `resolution::resolve_sources` for named in-memory sources and `resolution::resolve_project` for a filesystem root and entry modules. These entry points load imported operator headers before parsing dependent expressions. `Parser::new` alone does not load modules and therefore cannot infer imported fixities. Resolved modules retain syntax, bindings, and references. Value-member references remain deferred for type-directed resolution; the resolver currently stops at the first diagnostic.

### Acceptance Criteria

* every declaration is importable;
* duplicate definitions are rejected;
* except in corollaries, acyclic forward declaration and proof references are resolved after declaration collection; cyclic dependencies are rejected;
* corollary signatures and proofs cite only previously declared results;
* module cycles are rejected;
* operator and term namespace collisions are reported separately;
* witness variables cannot escape lexical scopes.

## 6. Phase C: Core Types

### Core Data Types

The core should contain:

* `Set`, `Prop`, `True`, and `False`;
* variables and constants;
* equality;
* membership;
* implication;
* biconditional;
* conjunction;
* disjunction;
* negation;
* universal quantification;
* existential quantification;
* unique existential quantification.

### Elaboration

Membership restrictions are explicit propositions:

```text
forall x { x : A => P[x] }
exists x { x : A and P[x] }
exists! x { x : A and P[x] }
```

`let x;` introduces a fresh local name with implicit condition `true`, requiring a derivation of `exists x { true }`. `let x with P[x];` introduces a witness only after the corresponding existential is established.

### Acceptance Criteria

* alpha-equivalent terms compare equal;
* capture is prevented;
* quantifiers and `let` preserve their explicit propositions;
* transparent definitions unfold only in permitted contexts;
* ZFC facts remain separate from ordinary definitions.

## 7. Phase D: Proof Kernel

### Proof Nodes

Implement hygienic named proof nodes:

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

### Kernel Operations

The checker must implement:

* context lookup;
* proposition well-formedness;
* substitution;
* freshness;
* the natural-deduction rules;
* definitional reduction;
* ZFC axiom lookup;
* proof-object rechecking;
* trust dependency collection.

### Kernel Boundary

No parser may construct proof nodes without kernel verification. Proof objects can be serialized, but source text alone must never be trusted.

## 8. Phase E: Declaration Elaboration

### `suppose`

Add the proposition to $\Gamma$, optionally bind it to an `as` label, and use scoped implication introduction for `suppose P { ... }`.

### `then`

Check that the proposition follows from $\Gamma$. An optional `by H` restricts use to the named fact or theorem and its proof dependencies.

### `let`

Introduce fresh local names with the asserted condition, or `true` if none is supplied. Witnesses require a derivation of the corresponding existential, optionally restricted by `by`; enforce existential-elimination scope restrictions. Equality and operator aliases are expressed in the proposition.

### `let!`

Require a derivation of unique existence, optionally restricted by `by E`, introduce fresh scoped witnesses, add the joint condition, and reject conclusions that mention the witnesses outside the block. When no condition is supplied, the condition is `true` and unique existence for that condition is still required.

### `sorry`

Create a trust node and include it in every theorem export. `sorry` does not hide incompleteness from diagnostics or trust metadata.

## 9. Phase F: ZFC and Postulates

Implement ZFC foundations:

* extensionality;
* pairing;
* union;
* power set;
* separation;
* replacement;
* infinity;
* foundation;
* choice.

Postulates:

* `axiom define` creates a primitive constant or function signature trust node;
* `axiom theorem` creates a proposition trust node;
* every trust node propagates into theorem dependency closures.

## 10. Phase G: Incremental Verification Cache

Cache canonical JSON records containing:

* source hash;
* source character offsets;
* resolved declaration IDs;
* proof-object JSON;
* theorem trust closure;
* ZFC foundation version;
* Bourbaki format version;
* compiler/kernel version;
* module dependency hashes.

Incremental checking must:

* invalidate declarations that changed;
* invalidate dependents through the module graph;
* retain unchanged proof objects;
* verify cached proof objects with the kernel;
* never treat a cache hit as proof validity.

## 11. Diagnostics

Diagnostics should use Rust-style text and stable `B` codes.

Each diagnostic contains:

* code;
* severity;
* primary source span;
* optional secondary spans;
* message;
* optional replacement suggestion;
* optional related declaration or proof fact.

Recommended implementation diagnostics include:

* undefined name;
* name collision;
* namespace mismatch;
* captured variable;
* scope escape;
* invalid witness;
* missing uniqueness proof;
* invalid definite description;
* non-derivable `then`;
* incomplete proof;
* unknown `by` source;
* cyclic module or proof dependency;
* invalid postulate;
* untrusted proof object.

## 12. CLI

The interface is:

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

Command behavior:

* `check` verifies source and proof objects. No paths checks the current project.
* `build` verifies and writes canonical verification artifacts.
* `lsp` starts the shared language-server implementation over stdio.
* `fmt` normalizes source formatting without changing its AST or proof meaning.
* `doc` generates documentation from declarations and proof metadata.
* `clean` removes local verification caches without deleting source files.
* `trust` reports every trust dependency visible from the selected sources.
* `axioms` reports axiom and primitive-definition dependencies.
* `show proof <name>` prints the theorem's canonical proof object.
* `cache status` reports cache validity and dependency state.

Exit behavior:

* exit 0 only when every proof is complete and trust checks are reported;
* exit 1 for source or proof errors;
* exit 2 for invocation or project configuration errors.

Build and cache commands must never convert an incomplete proof into a verified one. `sorry` dependencies remain visible in trust reports and exported metadata.

`sorry` results are warnings or error-status trust reports, never silent success. The exact exit policy should treat exported incomplete proofs as an error unless the invoking project explicitly enables a development mode.

## 13. Testing

### Unit Tests

Test:

* lexer edge cases;
* precedence and associativity;
* AST spans;
* alpha-equivalence;
* substitution;
* freshness;
* every kernel rule;
* module resolution;
* cache invalidation.

### Integration Tests

Test complete `.brk` files for:

* identity;
* implication contraction;
* subset transitivity;
* existential witness extraction;
* unique existence;
* `let!`;
* `sorry`;
* module imports;
* dotted-module imports and aliases;
* operator aliases.

### Property and Fuzz Tests

Property-test:

* parser round trips;
* alpha-equivalent propositions;
* substitution capture avoidance;
* proof-object rechecking;
* cache hit equals cache miss;
* module resolution determinism.

Fuzz the lexer and parser with no panic and bounded memory use.

## 14. Proof Corpus

Before the implementation milestone is complete, include a small corpus:

* propositional identity;
* modus ponens;
* conjunction and disjunction;
* universal introduction/elimination;
* existential introduction/elimination;
* unique existence;
* equality substitution;
* a ZFC extensionality proof;
* a transparent definition;
* a module import;
* an exported `sorry`.

Every corpus item has:

* source file;
* expected AST shape;
* expected proof-object hash or normalized proof shape;
* expected trust closure;
* expected diagnostics.

The standard library is not part of the first implementation corpus. Core conformance is demonstrated with `Set`, `Prop`, equality, membership, quantifiers, and ZFC proof nodes only.

## 15A. First-Milestone Conformance Corpus

The implementation milestone is complete only when all items pass without `sorry`:

1. Identity: `P => P`.
2. Implication contraction.
3. Conjunction introduction/elimination.
4. Disjunction case elimination.
5. Universal introduction/elimination.
6. Existential introduction/elimination.
7. Reflexivity of equality.
8. Substitution of equality.
9. Subset transitivity.
10. Existence of a reflexive member for a nonempty set.
11. Transparent parameterized definition.
12. Axiom theorem dependency.
13. Unique-existence elaboration.
14. Definite-witness extraction.
15. Dotted module import and alias.
16. Non-associative, left-associative, right-associative, prefix, and postfix operators.

Each corpus item must expose:

* canonical AST;
* canonical proof-object JSON;
* canonical theorem hash;
* trust closure;
* diagnostics;
* cache-hit and cache-miss equivalence.

The first two corpus proof objects have this normalized shape:

```json
{
  "version": 1,
  "root": "identity-implication-intro",
  "nodes": [
    {
      "id": "identity-assumption",
      "kind": "assume",
      "inputs": [],
      "conclusion": "P",
      "payload": { "assumption": "P" }
    },
    {
      "id": "identity-implication-intro",
      "kind": "implication_intro",
      "inputs": ["identity-assumption"],
      "conclusion": "P => P",
      "payload": {
        "assumption": "P",
        "body": "identity-assumption"
      }
    }
  ]
}
```

```json
{
  "version": 1,
  "root": "reflexivity-existential-root",
  "nodes": [
    {
      "id": "reflexivity-witness",
      "kind": "exists_intro",
      "inputs": [],
      "conclusion": "exists x { x : A and x = x }",
      "payload": {
        "witness": "a",
        "witness_type": "A",
        "body": "equality-refl-a"
      }
    },
    {
      "id": "equality-refl-a",
      "kind": "equality_refl",
      "inputs": [],
      "conclusion": "a = a",
      "payload": { "term": "a" }
    }
  ]
}
```

## 15. Implementation Stages

### Stage 1: Lexer and parser

Exit when source text becomes a typed AST with exact spans.

### Stage 2: Name and module resolution

Exit when declarations and uses resolve deterministically.

### Stage 3: Core propositions

Exit when propositions, terms, and quantifier lowering are typed.

### Stage 4: Kernel checker

Exit when natural-deduction and ZFC proof objects can be checked independently.

### Stage 5: Proof elaboration

Exit when `suppose`, `let`, `let!`, `then`, and `sorry` lower correctly.

### Stage 6: Cache

Exit when repeated and incremental checks produce the same trust closure and proof result.

### Stage 7: CLI and corpus

Exit when `bourbaki check [paths...]` passes the test corpus and emits reproducible diagnostics.

### Stage 8: Language server

Exit when the language server:

* reports the same diagnostics as the CLI;
* updates diagnostics incrementally;
* provides hover and go-to-definition;
* provides completion for visible names and operators;
* exposes document symbols and proof-state context;
* never completes or accepts a proof on its own.

No enum, record, or structure implementation is part of the first kernel milestone. The LSP consumes kernel features but does not extend the trust kernel.

## 16. Post-Milestone Planning

The following features require separate implementation stages after the kernel, cache, CLI, and language server are stable:

* `enum` construction and finite-type elaboration;
* `struct` records and field projection;
* algebraic and topological structure predicates;
* bundled and unbundled structure assumptions;
* lambda terms and set comprehensions;
* a ZFC standard-library package;
* package discovery for dotted modules;
* expanded Rust-style text diagnostic rendering;
* proof-corpus and conformance tests for tutorial examples.

These features must elaborate to the same kernel rather than extend it. Future work should add no implicit proof rule, automate no proof step, and preserve every theorem's trust closure.

No additional language-design decisions are required before implementing the kernel milestone.
