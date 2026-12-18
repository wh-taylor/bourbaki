# Definitions and Equality

This chapter explains the three distinct ways a mathematical name receives meaning: definitional equality, specification, and axiom.

## Transparent Definitions

The `:=` form binds a name directly to an existing expression:

```brk
define Doubleton[a, b] := { a, b };
```

After this declaration, `Doubleton[a, b]` is definitionally equal to `{ a, b }`. It adds no new mathematical fact.

Parameterized definitions bind every parameter explicitly:

```brk
define Double[a] := { a, a };
define Pair[a, b] := { { a }, { a, b } };
```

The proof checker may unfold these definitions while checking types and propositions.

Transparent definitions must be acyclic. Recursive transparent definitions are not a valid core feature.

## Specification Definitions

Some objects are best introduced by their governing properties:

```brk
define P : preimage[f, V] {
    then P : Set;
    then P subset domain[f];
    then forall x : domain[f] {
        x : P <=> f[x] : V
    };
}
```

The block does not prove that `P` exists globally. It describes the concept `P`, with requirements that must be discharged for a concrete use or proof.

Specifications may describe:

* sets;
* relations;
* functions;
* structures;
* named properties of an existing object.

## Axioms

Use `axiom theorem` for a postulated proposition:

```brk
axiom theorem extensionality {
    suppose A, B : Set;
    suppose forall x : Set { x : A <=> x : B };
    then A = B;
}
```

An axiom theorem has no proof block. Every use records an axiom dependency.

Use `axiom define` only for a genuinely primitive constant or signature:

```brk
axiom define successor[x : Set] : Set;
```

A primitive set constant or function should not be used simply to avoid writing a construction.

## Equality

There are three related symbols:

* `=` is proposition equality.
* `:=` introduces definitional equality.
* `<=>` is logical biconditional.

Equality reflexivity requires no premise:

```brk
then a = a;
```

Equality substitution replaces an equal term in a proposition:

```brk
then a = b;
then P[a];
then P[b];
```

The exact replacement step should be justified by the equality fact.

## Equality Bindings

Use `let` to create a local name with an equality:

```brk
let y = f[x];
```

This is shorthand for:

```brk
let y with y = f[x];
```

The checker now knows that `y` and `f[x]` are equal in the scope.

## Biconditional

The proposition:

```brk
P <=> Q
```

is equivalent to:

```brk
(P => Q) and (Q => P)
```

A proof of a biconditional usually proves both directions in separate supposition scopes.

## Next

Continue to [Libraries and Worked Proofs](./libraries-and-worked-proofs.md) for module imports and complete proof composition.
