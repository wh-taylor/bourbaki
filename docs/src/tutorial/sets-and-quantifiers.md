# Sets and Quantifiers

Set membership is a proposition:

```brk
x : A
```

The proposition says that `x` is a member of set `A`. Quantified statements express restrictions explicitly as propositions.

## Universal Quantification

This proposition says that every member of `A` satisfies `P`:

```brk
forall x { x : A => P[x] }
```

To prove it, introduce an arbitrary member:

```brk
theorem reflexivity_on_members {
    suppose A : Set;
    then forall x { x : A => x = x };
} proof {
    suppose A : Set;
    suppose x : A;
    then x = x;
    then forall x { x : A => x = x };
}
```

Here `x` is a fresh hypothetical member. Universal introduction discharges its membership assumption, so this does not assert that `A` is nonempty. The name must not escape the local proof scope.

To use a universal fact, provide a member of the quantified set:

```brk
suppose forall x { x : A => P[x] } as allP;
then a : A;
then P[a] by allP;
```

## Existential Quantification

This proposition says that at least one member of `A` satisfies `P`:

```brk
exists x { x : A and P[x] }
```

To prove it, supply a witness:

```brk
theorem nonempty_has_reflexive_member {
    suppose A : Set;
    suppose exists x { x : A };
    then exists x { x : A and x = x };
} proof {
    suppose A : Set;
    suppose exists x { x : A } as nonempty;
    let a with a : A by nonempty;
    then a = a;
    then exists x { x : A and x = x };
}
```

The statement `exists x { x : A }` says that `A` has a member. `let a with a : A by nonempty;` extracts a member from that fact.

Without `by nonempty`, the same `let` uses the active context instead of citing a particular source.

## Extracting a Witness with Properties

If the existential also carries a property:

```brk
suppose exists x { x : A and P[x] } as witness;
let a with a : A and P[a] by witness;
then P[a];
```

The extraction adds both `a : A` and `P[a]` to the local context.

## Unique Existential Quantification

Exactly one member of `A` may satisfy a property:

```brk
exists! x { x : A and P[x] }
```

This means both:

* at least one member satisfies `P`;
* every satisfying member equals the chosen witness.

It desugars to:

```brk
exists x {
    x : A and P[x] and forall y {
        (y : A and P[y]) => y = x
    }
}
```

## Definite Witnesses

Once uniqueness has been proved, `let!` names the unique member:

```brk
let! a with a : A and P[a] by uniqueness;
then P[a];
```

The definite witness is local. It may not escape its scope with a conclusion that depends on the name.

Without an explicit condition, `let! a;` still requires a proof of `exists! a { true }`.

## Subset and Intersection Examples

If a locally declared word operator denotes inclusion, the relationship can be written:

```brk
A `subset` B
```

For checking purposes, this means:

```brk
forall x { x : Set => (x : A => x : B) }
```

A subset transitivity proof follows this shape:

```brk
theorem subset_transitivity {
    suppose A : Set and B : Set and C : Set;
    suppose forall x { x : Set => (x : A => x : B) };
    suppose forall x { x : Set => (x : B => x : C) };
    then forall x { x : Set => (x : A => x : C) };
} proof {
    suppose A : Set and B : Set and C : Set;
    suppose forall x { x : Set => (x : A => x : B) } as h1;
    suppose forall x { x : Set => (x : B => x : C) } as h2;

    suppose x : Set;
    suppose x : A {
        then x : B by h1;
        then x : C by h2;
    }
    then x : A => x : C;
    then forall x { x : Set => (x : A => x : C) };
}
```

The proof proves the membership implication for an arbitrary `x`, then introduces it as a universal statement.

## Next

Continue to [Definitions and Equality](./definitions-and-equality.md) to see how named sets and transparent definitions interact with quantified propositions.
