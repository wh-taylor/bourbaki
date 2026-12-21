# Definitions and Structures

This chapter summarizes surface declaration forms. Tutorial examples are in [Definitions and Equality](../tutorial/definitions-and-equality.md); exact elaboration rules are in [Formal Core](./core.md) and [Complete Language Specification](./specification.md).

## Transparent Definitions

```brk
define Empty = {};
```

Transparent definitions introduce definitional equality. They do not add a theorem or trust dependency. The spelling `:=` is reserved for future imperative assignment.

For a previously defined set `A`, a function can be defined using a lambda:

```brk
define identity = lambda x : A { x };
```

Recursive transparent definitions are prohibited.

## Specification Definitions

```brk
define P : preimage[f, V] {
    then P : Set;
    then forall x { x : Set => (x : P => x : domain[f]) };
    then forall x {
        x : domain[f] => (x : P <=> f[x] : V)
    };
}
```

Specification definitions describe the properties of a concept. They do not prove that the concept exists globally.

## Postulates

For a previously defined set `Natural`:

```brk
axiom define successor : Natural -> Natural;
```

`axiom define` introduces a primitive constant or function signature and records it as a trust dependency.

For postulated propositions, use `axiom theorem`.

## Functions

```brk
f : X -> Y
f[x]
(X, Y) -> Z
f[x, y]
```

An arrow denotes a total function in ZFC. Multiargument arrows reduce to tuple domains. Bracket application requires the argument to belong to the function domain.

## Structures

```brk
define G : Group[infixl 50 (*)] {
    then G : Set;
    then (*) : (G, G) -> G;
    then forall a, b, c {
        (a : G and b : G and c : G) => (a * b) * c = a * (b * c)
    } as associativity;
}
```

Structures are predicates. Named requirements with `as` become labeled proof facts of a verified structure instance.

## Enum and Record Forms

Enum and record elaboration are post-milestone features:

* `enum` creates finite constants, pairwise inequality facts, membership facts, and exhaustiveness.
* `struct` creates a record set, field projections, and construction/elimination requirements.

Neither form adds a trusted inference rule.
