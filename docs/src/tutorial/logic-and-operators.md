# Logic and Operators

Bourbaki separates propositions from terms and gives custom notation lexical scope.

## Logical Connectives

The core propositions include conjunction, disjunction, negation, implication, biconditional, and equality:

```brk
P and Q
P or Q
not P
P => Q
P <=> Q
a = b
```

### Conjunction

A conjunction asserts both parts:

```brk
suppose P and Q as pq;
then P;
then Q;
```

To prove a conjunction, prove both propositions:

```brk
then P;
then Q;
then P and Q;
```

### Disjunction

A disjunction asserts at least one of its parts:

```brk
P or Q
```

Handle every branch when eliminating a disjunction:

```brk
suppose P or Q as cases;
suppose P {
    then R;
}
suppose Q {
    then R;
}
then R;
```

The result must not depend on a branch-specific witness if it is to escape the branches.

### Negation

In the classical core, `not P` is equivalent to `P => false`. Contradiction elimination and excluded middle are ZFC or standard-library principles.

### Implication

Use a scoped supposition:

```brk
suppose P {
    then Q;
}
then P => Q;
```

### Biconditional

Prove both directions:

```brk
suppose P {
    then Q;
}
then P => Q;

suppose Q {
    then P;
}
then Q => P;

then P <=> Q;
```

## Custom Infix Operators

An operator is introduced with a fixity and precedence:

```brk
infixl 50 +;
infixr 40 ^;
infix 60 ~~;
```

* `infixl` parses repeated uses from the left.
* `infixr` parses repeated uses from the right.
* `infix` is non-associative.

Left-associative parsing:

```text
a - b - c -> (a - b) - c
```

Right-associative parsing:

```text
a ^ b ^ c -> a ^ (b ^ c)
```

Precedence ranges from `1` through `199`. Larger numbers bind more tightly. Levels 200 and above belong to fixed Bourbaki syntax:

```brk
infixl 50 +;
infixl 60 *;
```

Then `a + b * c` parses with `*` before `+`.

An operator introduced without a fixity declaration defaults to `infixl 50`.

## Prefix Operators

Declare prefix notation separately:

```brk
prefix 70 !;
```

It supports expressions such as `!P`.

## Postfix Operators

Declare postfix notation with:

```brk
postfix 80 ?;
```

It supports expressions such as `a?`. The resulting term or proposition must still be well-formed.

## Operator Aliases

Give an existing operation local infix notation:

```brk
let infix (*) = G.(*);
```

The alias belongs to the current scope. It does not define a new operation or add a proof fact.

## Operator Scope

Operator declarations affect parsing in the block where they are introduced. Reusing an operator from a library should accompany it with a local fixity if the module does not provide one.

Operators and ordinary names use separate namespaces. Declaring notation does not add a ZFC constant or theorem.

**Next:** [Sets and Quantifiers](./sets-and-quantifiers.md).
