# Getting Started

Bourbaki is a human-readable proof-checking language. Its source files use the `.brk` extension.

The language is intentionally explicit. A Bourbaki proof reads from top to bottom: assumptions enter the active context, `then` statements add verified conclusions, and scoped assumptions disappear at the end of their scope.

Bourbaki does not search for or generate proof steps. Its checker verifies the steps that a user writes.

## Your First Proof

A theorem has a signature and a proof block:

```brk
theorem identity {
    suppose P : Prop;
    then P => P;
} proof {
    suppose P : Prop;
    suppose P {
        then P;
    }
    then P => P;
}
```

The signature declares `P : Prop` as a premise and `P => P` as the goal.

The proof reintroduces `P : Prop`, assumes `P` in a scoped block, and asserts `P` inside that block. Closing the block proves the implication.

## The Three Central Forms

### `suppose`

Adds a hypothesis:

```brk
suppose P : Prop;
suppose P;
```

### `let`

Introduces a local name:

```brk
let u;
let x with x : A;
let y with y = f[x];
```

`let x;` introduces a fresh local name with implicit condition `true` and requires evidence of `exists x { true }`. `let x with x : A;` introduces a local member only when the active context establishes that `A` is nonempty. Freshness of `x` does not itself justify membership.

### `then`

Adds a verified conclusion:

```brk
then P;
then P as P_again;
then P by P_again;
```

`as` names the conclusion. `by` cites the fact or theorem used to justify it.

## Check It

```text
bourbaki check identity.brk
```

The checker reports syntax errors, unresolved names, invalid scopes, and proof steps that do not follow from the active context.

## Continue

- [Writing Proofs](./writing-proofs.md) explains theorem structure and proof context.
- [Logic and Operators](./logic-and-operators.md) explains proposition connectives and custom notation.
- [Sets and Quantifiers](./sets-and-quantifiers.md) explains universal and existential statements.
- [Definitions and Equality](./definitions-and-equality.md) explains how names receive meaning.
- [Libraries and Worked Proofs](./libraries-and-worked-proofs.md) combines the core forms in complete examples.

The [Complete Language Specification](../reference/specification.md) is normative; the tutorial is intended for learning from examples.

**Next:** [Writing Proofs](./writing-proofs.md).
