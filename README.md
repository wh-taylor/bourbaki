# Bourbaki

A declarative, human-readable proof-checking language for classical mathematics over ZFC set theory.

Bourbaki is written in Rust. Its design goal is to make the structure of a mathematical proof as explicit as the proof itself: hypotheses enter lexical scopes, `then` assertions are checked against the active context, and witness names cannot escape the scope that introduced them.

Bourbaki is not an automated theorem prover. It verifies explicit proof steps and records any axiom or `sorry` dependency in the resulting trust metadata.

## Example

```brk
theorem identity {
    suppose P : Prop;
    then P => P;
} proof {
    suppose P : Prop;
    suppose P {
        then P;
    }
    then P => P;
}
```

A theorem has a signature and a proof. The signature declares premises and the final goal. The proof block reintroduces the premises and derives the goal through `suppose`, `let`, `then`, and `by`.

## What the Language Provides

- Classical first-order logic and ZFC set theory
- Human-readable natural-deduction proofs
- Typed `forall`, `exists`, and `exists!` propositions
- Scoped existential witnesses and definite `the` witnesses
- Transparent definitions with `:=`
- Specification definitions with `define`
- Explicit `axiom theorem` and `axiom define` trust dependencies
- Dotted modules and imports
- Lemmas, corollaries, named proof facts, and explicit `sorry` markers
- A Rust language server for diagnostics, navigation, hover, and proof-context display
- Canonical JSON proof objects and verification-cache metadata

## Documentation

The book is organized into a tutorial followed by reference material:

1. [Getting Started](./docs/src/tutorial/getting-started.md)
2. [Writing Proofs](./docs/src/tutorial/writing-proofs.md)
3. [Logic and Operators](./docs/src/tutorial/logic-and-operators.md)
4. [Sets and Quantifiers](./docs/src/tutorial/sets-and-quantifiers.md)
5. [Definitions and Equality](./docs/src/tutorial/definitions-and-equality.md)
6. [Libraries and Worked Proofs](./docs/src/tutorial/libraries-and-worked-proofs.md)
7. [Complete Core Examples](./docs/src/tutorial/extended-examples.md)

Reference chapters:

- [Formal Core](./docs/src/core.md)
- [Theorems and Proofs](./docs/src/theorems.md)
- [Definitions and Structures](./docs/src/definitions.md)
- [Complete Language Specification](./docs/src/specification.md)
- [Glossary](./docs/src/glossary.md)
- [Reference Boundaries](./docs/src/reference-boundaries.md)
- [Implementation Plan](./docs/src/implementation.md)

The tutorial is for learning Bourbaki by example. The reference chapters define exact judgments, desugarings, proof objects, diagnostics, modules, and implementation behavior.

## Command Line

The primary command is `bourbaki check [paths...]`.

Additional commands provide verification builds, language-server startup, formatting, generated documentation, cache cleanup, trust inspection, proof-object inspection, and cache status.

The complete command surface is documented in [Complete Language Specification](./docs/src/specification.md) and [Implementation Plan](./docs/src/implementation.md).

## Build the Documentation

The documentation uses mdBook:

```text
mdbook build docs
```

The generated book is written to `docs/book`.

## Project Status

The language design and implementation plan are documented. Parser, kernel, cache, CLI, and language-server implementation are the next stage.