# Theorems and Proofs

This chapter is a reference summary for theorem declarations and proof statements. The tutorial examples are in [Writing Proofs](../tutorial/writing-proofs.md), [Sets and Quantifiers](../tutorial/sets-and-quantifiers.md), and [Libraries and Worked Proofs](../tutorial/libraries-and-worked-proofs.md).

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

A `theorem`, `lemma`, or `corollary` may have an attached proof or a standalone proof declared separately. A declaration is not proved until its proof is checked. These forms have the same proof semantics, but a corollary's signature and proof may cite only previously declared results.

```brk
axiom theorem extensionality {
    suppose A : Set and B : Set;
    suppose forall x { x : Set => (x : A <=> x : B) };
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
let u;
let x with x : A;
let y with y = f[x];
let a with a : A and P[a];
let a with a : A by existential_proof;
let a with a : A and P[a] by existential_proof;
```

`let x;` introduces a fresh local name with implicit condition `true` and requires evidence of `exists x { true }`. Both `let x with x : A;` and `let x with x : A by E;` require evidence that `A` is nonempty. The latter cites `E`; the former uses the active context. The joint proposition must be supported by evidence of suitable values.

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
exists! x { x : A and P[x] }
let! x with x : A and P[x] by uniqueness_proof;
```

The source of `let!` must prove the corresponding `exists!` proposition. Without an explicit condition, `let! x;` still requires `exists! x { true }`.

Exact inference rules are in [Formal Core](./core.md).
