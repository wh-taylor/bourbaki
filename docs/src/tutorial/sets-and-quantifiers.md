# Sets and Quantifiers

Set membership is a proposition:

```brk
x : A
```

The proposition says that `x` is a member of set `A`. Quantified statements specify a set and a property over that set.

## Universal Quantification

This proposition says that every member of `A` satisfies `P`:

```brk
forall x : A { P[x] }
```

It desugars to:

```brk
forall x { x : A => P[x] }
```

To prove it, introduce an arbitrary member:

```brk
theorem reflexivity_on_members {
    suppose A : Set;
    then forall x : A { x = x };
} proof {
    suppose A : Set;
    let x : A;
    then x = x;
    then forall x : A { x = x };
}
```

`let x : A` does not select a particular member. It introduces a fresh arbitrary member for universal reasoning. The final statement binds `x`, so that name must not escape the local proof scope.

To use a universal fact, provide a member of the quantified set:

```brk
suppose forall x : A { P[x] } as allP;
then a : A;
then P[a] by allP;
```

## Existential Quantification

This proposition says that at least one member of `A` satisfies `P`:

```brk
exists x : A { P[x] }
```

It desugars to:

```brk
exists x { x : A and P[x] }
```

To prove it, supply a witness:

```brk
theorem nonempty_has_reflexive_member {
    suppose A : Set;
    suppose exists x : A;
    then exists x : A { x = x };
} proof {
    suppose A : Set;
    suppose exists x : A as nonempty;
    let a : A by nonempty;
    then a = a;
    then exists x : A { x = x };
}
```

The bare statement `exists x : A` is shorthand for an existential with no additional property. `let a : A by nonempty` extracts a member from that fact.

Plain `let a : A` is different: it introduces an arbitrary member for universal reasoning. It does not eliminate an existential.

## Extracting a Witness with Properties

If the existential also carries a property:

```brk
suppose exists x : A { P[x] } as witness;
let a : A with P[a] by witness;
then P[a];
```

The extraction adds both `a : A` and `P[a]` to the local context.

## Unique Existential Quantification

Exactly one member of `A` may satisfy a property:

```brk
exists! x : A { P[x] }
```

This means both:

* at least one member satisfies `P`;
* every satisfying member equals the chosen witness.

It desugars to:

```brk
exists x : A {
    P[x] and forall y : A {
        P[y] => y = x
    }
}
```

## Definite Witnesses

Once uniqueness has been proved, `the` names the unique member:

```brk
the a : A { P[a] } by uniqueness;
then P[a];
```

An alias is often more convenient:

```brk
let a = the b : A { P[b] } by uniqueness;
then P[a];
```

The definite witness is local. It may not escape its scope with a conclusion that depends on the name.

## Subset and Intersection Examples

Set relationships can be written directly:

```brk
A subset B
```

For checking purposes, this means:

```brk
forall x : Set { x : A => x : B }
```

A subset transitivity proof follows this shape:

```brk
theorem subset_transitivity {
    suppose A, B, C : Set;
    suppose A subset B;
    suppose B subset C;
    then A subset C;
} proof {
    suppose A, B, C : Set;
    suppose A subset B as h1;
    suppose B subset C as h2;

    let x : Set;
    suppose x : A {
        then x : B by h1;
        then x : C by h2;
    }
    then x : A => x : C;
    then forall x : Set { x : A => x : C };
}
```

The proof proves the membership implication for an arbitrary `x`, then introduces it as a universal statement.

## Next

Continue to [Definitions and Equality](./definitions-and-equality.md) to see how named sets and transparent definitions interact with quantified propositions.
