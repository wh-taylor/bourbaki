# Libraries and Imports

This chapter focuses on organizing reusable mathematics with dotted modules and imports.

## Modules

Modules use dotted names. Source files may correspond to:

```text
set_theory.brk
set_theory/subset.brk
```

Import declarations bring a module or a final declaration into scope:

```brk
import set_theory;
import set_theory.subset;
import set_theory.subset.subset_transitivity;
import set_theory.subset.subset_transitivity as transitivity;
```

Every declaration is importable. Bourbaki does not have private declarations or Rust-style `crate`, `super`, or `self` paths.

## Module Alias Example

```brk
import set_theory.subset as subsets;
then subsets.subset_transitivity;
```

A module alias does not change the declaration or proof object. It only provides a shorter local name.

## Trust and Imports

Imported theorems bring their trust dependencies with them. An imported `sorry` or axiom remains visible in the trust closure of any later proof.

Use `bourbaki trust` or `bourbaki axioms` to inspect those dependencies after the CLI is implemented.

## Next

Continue to [Complete Core Examples](./extended-examples.md) for complete proofs that combine these features.
