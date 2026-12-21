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

Custom fixities follow lexical scope. Declare them with `let`, `fix`, or a structure declaration parameter such as `define G : Group[infixl 50 (*)] { ... }`. These declarations do not change notation across modules:

```brk
let infixl 50 (+) with P[(+)];
let infixl 50 (-) with P[(-)];
let infixr 40 (^) with P[(^)];
let infix 60 (~~) with P[(~~)];
```

The fixity in `define G : Group[infixl 50 (*)] { ... }` is available in the declaration body. A structure application takes an operator value instead of introducing a fixity:

```brk
let infixl 50 (+);
fix G;
suppose G : Group[(+)];
```

An unannotated introduced operator defaults to non-associative infix at precedence 50.

Word operators use backticks in declarations and uses:

```brk
let infix 50 (`subset`) with P[(`subset`)];
then A `subset` B;
```

Without backticks, `subset` is an ordinary identifier.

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
let infixl 50 (+) with P[(+)];
let infixl 60 (*) with P[(*)];
```

Then `a + b * c` parses with `*` before `+`.

Using a custom operator before declaring its fixity in the current or an enclosing block is an error. If a fixity declaration omits its precedence, it defaults to `50`.

## Prefix Operators

Declare prefix notation separately:

```brk
let prefix 70 (!) with P[(!)];
```

It supports expressions such as `!P`.

## Postfix Operators

Declare postfix notation with:

```brk
let postfix 80 (?) with P[(?)];
```

It supports expressions such as `a?`. The resulting term or proposition must still be well-formed.

## Operator Aliases

Give an existing operation local infix notation:

```brk
let infixl 50 (*) with (*) = G.(*);
```

The alias belongs to the current scope. Its equality must be justified like any other `let` proposition.

## Operator Scope

Operator declarations affect parsing from their declaration onward in the current block. Nested blocks inherit enclosing fixities; a nested declaration can shadow one, and that shadow disappears when the nested block ends. A fixity is not exported from its block or imported with a module. Import an operator with its fixity using `import algebra.(+);`, or override it locally with `import algebra.(+) as infixl 50 (+);`.

Operators and ordinary names use separate namespaces. Declaring notation does not add a ZFC constant or theorem.

**Next:** [Sets and Quantifiers](./sets-and-quantifiers.md).
