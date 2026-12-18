# Formal Core

Bourbaki surface syntax is elaborated into a small, classical first-order logic core over ZFC sets.

## Judgments

The checker has three primitive judgments:

* $\Gamma \vdash P : \mathrm{Prop}$: $P$ is a well-formed proposition.
* $\Gamma \vdash t : A$: term $t$ has set/type $A$. For set-theoretic membership, the proposition $t : A$ means $t \in A$.
* $\Gamma \vdash P$: proposition $P$ is proved from the context $\Gamma$.

For this core, `Set` and `Prop` are universe symbols, not ordinary propositions. `A : Set` means that $A$ is a set. `P : Prop` means that $P$ is a proposition. The colon is not a reusable abbreviation for arbitrary mathematical notions: surface constructs such as `S : Group` are elaborated into propositions or type-class-style predicates, and `x : A` is elaborated to membership when $A$ is a set.

A term is either a variable, a constant, a function application, or a set-theoretic term. Bourbaki may normalize transparent definitions definitionally, but it must never use a definition to introduce a proposition that has not been proved or postulated.

## Core Propositions

The core propositions are:

* Equality: `t = u`
* Membership: `t : A`
* Implication: `P => Q`
* Biconditional: `P <=> Q`
* Conjunction: `P and Q`
* Disjunction: `P or Q`
* Negation: `not P`
* Universal quantification: `forall x : A { P }`
* Existential quantification: `exists x : A { P }`
* Unique existential quantification: `exists! x : A { P }`

The typed quantifiers are syntactic sugar:

* `forall x : A { P }` desugars to `forall x { x : A => P }`.
* `exists x : A { P }` desugars to `exists x { x : A and P }`.
* Bare `exists x : A` desugars to `exists x { x : A }`.
* `exists! x : A { P }` desugars to
  `exists x : A { P[x] and forall y : A { P[y] => y = x } }`.

For binding lists, elaboration is left-to-right and nested:

```text
forall x : A, y : B { P }
  -> forall x { x : A => forall y { y : B => P } }

exists x : A, y : B { P }
  -> exists x { x : A and exists y { y : B and P } }

exists! x : A, y : B { P }
  -> exists x : A {
       exists y : B {
         P[x,y] and
         forall x2 : A {
           forall y2 : B {
             P[x2,y2] => x = x2 and y = y2
           }
         }
       }
     }
```

Grouped `suppose P, Q : Prop;` elaborates to two flat suppositions. `let x, y : A;` elaborates to two separate fresh local introductions.

The following are constants of the core:

* `Set`
* `Prop`
* `true`
* `false`

ZFC membership, equality, and the ZFC axioms are part of the trusted foundation. The kernel does not infer new ZFC facts from ordinary definitions.

The initial ZFC foundation includes extensionality, pairing, union, power set, separation, replacement, infinity, foundation, and choice. These schemas are trusted kernel axioms, not consequences of ordinary syntax or transparent definitions. `axiom theorem` may declare additional explicitly accepted axioms, but never modifies the built-in ZFC foundation.

The first-milestone kernel represents each built-in ZFC fact through a named kernel node:

```text
zfc_extensionality
zfc_pairing
zfc_union
zfc_power_set
zfc_separation
zfc_replacement
zfc_infinity
zfc_foundation
zfc_choice
```

No proof node may construct or rename these axioms dynamically. Their formulas are fixed in the kernel implementation and include:

* **Extensionality:** sets with equal members are equal.
* **Pairing:** for sets $a,b$, a set $\{a,b\}$ exists.
* **Union:** for a set $F$, a union set $\bigcup F$ exists.
* **Power set:** for a set $A$, a set of all subsets $\mathcal P(A)$ exists.
* **Separation:** for set $A$ and proposition $P$, $\{x\in A\mid P[x]\}$ exists.
* **Replacement:** the image of a set under a functional relation is a set.
* **Infinity:** an inductive set exists.
* **Foundation:** every nonempty set has an $\in$-minimal member.
* **Choice:** every set of nonempty sets has a choice function.

The first-milestone formulas use these precise forms:

```text
extensionality:
  forall A : Set { forall B : Set {
    (forall x : Set { x : A <=> x : B }) => A = B
  } }

pairing:
  forall a : Set { forall b : Set {
    exists C : Set { forall x : Set { x : C <=> (x = a or x = b) } }
  } }

union:
  forall F : Set { exists U : Set {
    forall x : Set { x : U <=> exists A : Set { A : F and x : A } }
  } }

power_set:
  forall A : Set { exists P : Set {
    forall B : Set { B : P <=> forall x : Set { x : B => x : A } }
  } }

separation:
  forall A : Set { exists B : Set {
    forall x : Set { x : B <=> (x : A and P[x]) }
  } }

replacement:
  forall A : Set {
    (forall x : Set { x : A =>
      exists! y : Set { R[x,y] } }) =>
    exists I : Set { forall y : Set {
      y : I <=> exists x : Set { x : A and R[x, y] }
    } }
  }

infinity:
  exists I : Set { empty : I and
    forall x : Set { x : I => succ[x] : I } }

foundation:
  forall A : Set {
    A != empty => exists x : Set {
      x : A and forall y : Set { y : A => not y : x }
    }
  }

choice:
  forall F : Set {
    (forall A : Set { A : F => A != empty }) =>
    exists c : Set {
      c : (F -> union[F]) and
      forall A : Set { A : F => c[A] : A }
    }
  }
```

For separation and replacement, $P$ and $R$ are kernel schemas:

```text
SeparationSchema {
  parameters: TermId[],
  bound_variable: TermId,
  proposition: PropositionId
}

ReplacementSchema {
  parameters: TermId[],
  relation: PropositionId,
  source_variable: TermId,
  target_variable: TermId
}
```

The separation schema is instantiated once per proposition $P$. Alpha-equivalent schema propositions receive the same ZFC proof-node payload after canonicalization.

The replacement schema requires $R[x,y]$ to be functional for all $x$ in the source set:

```text
forall x : Set { forall y1 : Set { forall y2 : Set {
  (x : A and R[x,y1] and R[x,y2]) => y1 = y2
} } }
```

The first implementation uses a fixed ZFC foundation hash. Changing these formulas invalidates proof artifacts.

## Natural-Deduction Rules

The proof checker accepts a `then` statement only when the statement is derivable from $\Gamma$.

* **Implication introduction:** From $\Gamma, P \vdash Q$, infer $\Gamma \vdash P => Q$.
* **Implication elimination:** From $\Gamma \vdash P => Q$ and $\Gamma \vdash P$, infer $\Gamma \vdash Q$.
* **Conjunction introduction:** From $\Gamma \vdash P$ and $\Gamma \vdash Q$, infer $\Gamma \vdash P and Q$.
* **Conjunction elimination:** From $\Gamma \vdash P and Q$, infer $\Gamma \vdash P$ and $\Gamma \vdash Q$.
* **Disjunction introduction:** From $\Gamma \vdash P$, infer $\Gamma \vdash P or Q$ and $\Gamma \vdash Q or P$.
* **Disjunction elimination:** From $\Gamma \vdash P or Q$, $\Gamma, P \vdash R$, and $\Gamma, Q \vdash R$, infer $\Gamma \vdash R$.
* **Negation:** In the classical core, `not P` is `P => false`; contradiction elimination proves any proposition from `P and not P`.
* **Excluded middle:** For every proposition $P$, $\Gamma \vdash P or not P`.
* **False elimination:** From $\Gamma \vdash false`, infer $\Gamma \vdash Q$ for every proposition $Q$.
* **Universal introduction:** From $\Gamma, a : A \vdash P[a]$, where $a$ is fresh, infer $\Gamma \vdash \mathrm{forall}\ x:A\ \{P\}$.
* **Universal elimination:** From $\Gamma \vdash \mathrm{forall}\ x:A\ \{P\}$ and $\Gamma \vdash t : A$, infer $\Gamma \vdash P[t]$.
* **Existential introduction:** From $\Gamma \vdash t : A$ and $\Gamma \vdash P[t]$, infer $\Gamma \vdash \mathrm{exists}\ x:A\ \{P\}$.
* **Existential elimination:** From $\Gamma \vdash \mathrm{exists}\ x:A\ \{P\}$, $\Gamma, a : A, P[a] \vdash Q$, and $a$ fresh in $Q$ and $\Gamma$, infer $\Gamma \vdash Q$.
* **Unique-existential introduction:** From $\Gamma \vdash t : A$, $\Gamma \vdash P[t]$, and $\Gamma \vdash \mathrm{forall}\ y:A\ \{P[y] \Rightarrow y=t\}$, infer $\Gamma \vdash \mathrm{exists!}\ x:A\ \{P\}$.
* **Unique-existential elimination:** From $\Gamma \vdash \mathrm{exists!}\ x:A\ \{P\}$ and $\Gamma, a:A,P[a],\mathrm{forall}\ y:A\{P[y]\Rightarrow y=a\}\vdash Q$, with $a$ fresh in $Q$ and $\Gamma$, infer $\Gamma \vdash Q$.
* **Equality reflexivity:** $\Gamma \vdash t = t$.
* **Equality substitution:** From $\Gamma \vdash t = u$ and $\Gamma \vdash P[t]$, infer $\Gamma \vdash P[u]$ for exactly one occurrence path selected by $P$. The occurrence path is included in the proof-object payload.
* **Biconditional:** `P <=> Q` is `(P => Q) and (Q => P)`.

The rules above are the trusted kernel. Parsing and pretty printing must not add inference power. The language does not define tactics or automated proof search.

An explicit `sorry;` is a trust boundary, not a kernel inference rule. The checker accepts the containing proposition only as depending on a `sorry` node. The node must appear in the theorem's trust closure and exported proof metadata.

## Citations

`then Q by H` checks $Q$ against $\Gamma$. If $H$ is present, it resolves exactly one named fact or theorem. $H$ may justify an exact fact, an implication elimination, or a definitionally normalized form. It does not search for a proof.

Named conclusions become facts in $\Gamma$. They are available to later `then` statements, just as named hypotheses are.

## Substitution and Freshness

Bound variables are alpha-equivalent. An elaborator must rename variables to avoid capture and must reject shadowing that cannot be resolved unambiguously.

A witness introduced by:

```brk
let x : A with P[x] by E;
```

desugars to:

```brk
let x with x : A and P[x] by E;
```

must satisfy all of the following:

* `E` proves `exists x : A { P[x] }`;
* $x$ is fresh in $\Gamma$, $P[x]$, $Q$, and the remaining scope;
* $P[x]$ is added as a hypothesis;
* the original existential fact remains available;
* no conclusions that depend on $x$ escape the scope of the witness.

The witness form `let x : A by E` is shorthand for a bare existential proof `exists x : A { true }`. `let x : A` introduces an arbitrary fresh element for universal reasoning only; it never eliminates an existential.

## Unique Witnesses and Definite Descriptions

`exists! x : A { P }` is not a primitive proposition. It is the conjunction of existence and uniqueness:

```text
exists x : A { P[x] and forall y : A { P[y] => y = x } }
```

`the x : A { P } by E` introduces a definite witness only when $E$ proves `exists! x : A { P }`. It elaborates to unique-existential elimination: $x$ is fresh, $x : A$ and $P[x]$ are in the context, and uniqueness is available for all later derivations in the scope.

The checked form:

```brk
let result = the x : A { P[x] } by E;
```

elaborates to:

```brk
let x : A with P[x] by E;
let result = x;
```

`result` receives the unique witness, and `the` may not introduce an arbitrary element or a definite description without a uniqueness proof. No conclusion depending on the witness may escape the scope containing `the`.

## Transparent Definitions

`name := term` elaborates to an equality between `name` and `term` in the definitional environment. A parameterized definition must bind every parameter explicitly.

The checker must verify:

* the right-hand side is well-formed;
* all parameters are in scope;
* a definition name is not already declared;
* recursive definitions are explicitly prohibited unless a separate well-founded elaboration is supplied;
* definitional unfolding never changes the type or proposition being proved.

## Specification Definitions

A specification definition:

```brk
define x : Concept[arguments] {
    then R;
}
```

elaborates to a named predicate or a conjunction of named propositions. `then R` does not prove an additional fact globally; it requires an instance of `Concept` to satisfy $R$.

An identifier introduced by a specification definition is usable only after the specification has been discharged or proved for a concrete set or term.
