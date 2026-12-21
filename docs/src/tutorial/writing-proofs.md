# Writing Proofs

The active proof context is the central idea of Bourbaki. It contains the hypotheses, arbitrary elements, local names, and previously verified facts available at a particular point.

```text
suppose P;
then P;
```

The first line adds `P`. The second line is justified because `P` is present.

## Hypotheses

Use `suppose` to add a hypothesis:

```brk
suppose A : Set;
suppose A != empty;
```

`A : Set` says that `A` is a set. `A != empty` says that `A` is not the empty set. Set membership uses `:`, as in `x : A`.

A hypothesis remains in scope until the block containing it closes. A theorem signature reintroduces its hypotheses inside the proof block.

## Naming Facts

Use `as` to give a fact a citation name:

```brk
suppose forall x { x : Set => (x : A => x : B) } as subset_AB;
```

Use `by` to cite the fact in a later step:

```brk
then x : B by subset_AB;
```

The name `subset_AB` belongs to the proof fact, not to a new declaration. It remains available only in its lexical scope.

## Proving an Implication

An implication is proved by temporarily assuming its antecedent:

```brk
suppose P {
    then Q;
}
then P => Q;
```

Inside the braces, `P` is added to the context. At the closing brace, the proof must derive `Q`. Outside the block, only `P => Q` remains.

This is the standard pattern for both direct implications and nested subproofs:

```brk
suppose P => (P => Q) {
    suppose P {
        then P => Q;
        then Q;
    }
    then P => Q;
}
then (P => (P => Q)) => (P => Q);
```

The outer result does not leak the inner assumptions `P` or `P => (P => Q)`.

## Using a Known Proposition

The bare form:

```brk
then Q;
```

asks the checker to derive `Q` from the whole active context.

The citation form:

```brk
then Q by H;
```

restricts the justification to `H` and its dependencies.

When both are present, `as` comes before `by`:

```brk
then Q as q_step by H;
```

## Lemmas and Corollaries

Use `lemma` for a named helper theorem:

```brk
lemma subset_remainder {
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

A lemma has the same signature-and-proof structure as a theorem. Once proved, it becomes a fact that later proofs can cite.

`corollary` has the same proof semantics, but its signature and proof may cite only previously declared results. It communicates that a result follows closely from nearby theorems.

## Unfinished Proofs

An explicit `sorry;` marks a trust dependency:

```brk
then difficult_goal;
sorry;
```

It is visible rather than silent. Every theorem containing `sorry` records that trust dependency and is not a complete finished proof.

## Next

Continue to [Logic and Operators](./logic-and-operators.md) for `and`, `or`, `not`, `=>`, `<=>`, and custom fixity declarations.
