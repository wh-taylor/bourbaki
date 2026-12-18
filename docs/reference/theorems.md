# Theorems and Proofs

This chapter is a reference summary for theorem declarations and proof statements. The tutorial examples are in [Writing Proofs](./tutorial/writing-proofs.md), [Sets and Quantifiers](./tutorial/sets-and-quantifiers.md), and [Libraries and Worked Proofs](./tutorial/libraries-and-worked-proofs.md).

## Theorem Structure

```brk
theorem name {
    suppose premise : Prop;
    then conclusion;
} proof {
    suppose premise : Prop;
    ...
    then conclusion;
}
```

* Every signature premise is reintroduced in the proof block.
* The signature's final `then` is the theorem goal.
* The proof block must derive that goal through the kernel.
* Named proof facts remain in their lexical scope.

## Declaration Forms

`theorem` requires a proof block. `lemma` and `corollary` use the same semantics.

```brk
axiom theorem extensionality {
    suppose A, B : Set;
    suppose forall x : Set { x : A <=> x : B };
    then A = B;
}
```

`axiom theorem` declares a proposition without a proof and creates a trust dependency.

## Proof Statements

### `suppose`

```brk
suppose P;
suppose P as h;
```

Flat supposition adds a hypothesis. `as` gives it a citation name.

```brk
suppose P {
    then Q;
}
then P => Q;
```

A scoped supposition proves an implication.

### `let`

```brk
let x : A;
let y = f[x];
let a : A with P[a];
let a : A by existential_proof;
let a : A with P[a] by existential_proof;
```

Plain `let x : A` introduces an arbitrary element for universal reasoning. `let x : A by E` eliminates an existential witness.

### `then`

```brk
then Q;
then Q as q_step;
then Q by h;
then Q as q_step by h;
```

`then` asks the kernel to verify `Q`. `as` names the result and `by` restricts the justification.

### `sorry`

```brk
sorry;
```

Adds an explicit trust dependency. It does not prove the goal.

## Uniqueness

```brk
exists! x : A { P[x] }
the x : A { P[x] } by uniqueness_proof;
let x = the y : A { P[y] } by uniqueness_proof;
```

The source of `the` must prove `exists!`.

Exact inference rules are in [Formal Core](./core.md).
