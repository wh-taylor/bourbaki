# Reference Boundaries

## Proof Automation

Bourbaki does not synthesize proof steps, search for witnesses, complete goals, or infer theorem statements. The kernel verifies explicit source steps.

The language server may display context, goals, diagnostics, and citations, but it may not accept or complete an incomplete proof.

## External Tools

Formatting, build tools, documentation generation, caches, and editors remain outside the trusted kernel. Each result that affects a theorem must be rechecked by the kernel.

## First-Milestone Features

The initial implementation covers parsing, name and dotted-module resolution, core propositions, ZFC terms, hygienic proof objects, `suppose`, `fix`, `let`, `let!`, `then`, `sorry`, axioms, transparent definitions, diagnostics, JSON verification cache, CLI, and language server.

## Post-Milestone Features

Enum, record, structure, lambda, comprehension, and package features must elaborate into the existing core. They must not create hidden inference power or make a proof depend on an unverified elaboration.

The standard library is excluded from the implementation readiness definition. Parsers and kernels must not depend on names such as `Real`, `Natural`, `Integer`, `Group`, `NormedSpace`, `FiniteGraph`, or `VectorSpace`. These may be supplied later as declarations or axioms.
