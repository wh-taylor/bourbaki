# Complete Core Examples

These examples use only propositions, sets, equality, quantifiers, scoped suppositions, and named proof facts.

## Implication Contraction

```brk
theorem imp_contraction {
    suppose P, Q : Prop;
    then (P => (P => Q)) => (P => Q);
} proof {
    suppose P, Q : Prop;
    suppose P => (P => Q) {
        suppose P {
            then P => Q;
            then Q;
        }
        then P => Q;
    }
    then (P => (P => Q)) => (P => Q);
}
```

The two nested scopes discharge their assumptions before the outer implication remains.

## Subset Transitivity

```brk
theorem subset_transitivity {
    suppose A : Set;
    suppose B : Set;
    suppose C : Set;
    suppose forall x : Set { x : A => x : B };
    suppose forall x : Set { x : B => x : C };
    then forall x : Set { x : A => x : C };
} proof {
    suppose A : Set;
    suppose B : Set;
    suppose C : Set;
    suppose forall x : Set { x : A => x : B } as h1;
    suppose forall x : Set { x : B => x : C } as h2;
    let x : Set;
    suppose x : A {
        then x : B by h1;
        then x : C by h2;
    }
    then x : A => x : C;
    then forall x : Set { x : A => x : C };
}
```

This demonstrates universal introduction and implication scope.

## Nonempty Set Witness

```brk
theorem nonempty_reflexive_member {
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

The existential supplies the witness, and equality reflexivity supplies the property.

## Biconditional

```brk
theorem equivalence_example {
    suppose P : Prop;
    suppose Q : Prop;
    suppose P => Q;
    suppose Q => P;
    then P <=> Q;
} proof {
    suppose P : Prop;
    suppose Q : Prop;
    suppose P => Q as pq;
    suppose Q => P as qp;
    then (P => Q) and (Q => P);
    then P <=> Q;
}
```

The biconditional is the conjunction of both implications.
