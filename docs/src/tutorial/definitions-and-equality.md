# Definitions and Equality

This chapter explains the three distinct ways a mathematical name receives meaning: definitional equality, specification, and axiom.

## Transparent Definitions

An equality condition can bind a name directly to an existing expression:

```brk
define Empty = {};
```

After this declaration, `Empty` is definitionally equal to `{}`. It adds no new mathematical fact.

For a previously defined set `A`, a function can be defined using a lambda:

```brk
define identity = lambda x : A { x };
```

The proof checker may unfold these definitions while checking types and propositions. `:=` is reserved for future imperative assignment and is not currently a definition form.

Transparent definitions must be acyclic. Recursive transparent definitions are not a valid core feature.

## Specification Definitions

Some objects are best introduced by their governing properties:

```brk
define P : preimage[f, V] {
    then P : Set;
    then forall x { x : Set => (x : P => x : domain[f]) };
    then forall x {
        x : domain[f] => (x : P <=> f[x] : V)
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
    suppose A : Set and B : Set;
    suppose forall x { x : Set => (x : A <=> x : B) };
    then A = B;
}
```

An axiom theorem has no proof block. Every use records an axiom dependency.

Use `axiom define` only for a genuinely primitive constant or signature:

For a previously defined set `Natural`:

```brk
axiom define successor : Natural -> Natural;
```

A primitive set constant or function should not be used simply to avoid writing a construction.

## Equality

There are three related symbols:

* `=` is proposition equality.
* Transparent definitions introduce definitional equality.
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
