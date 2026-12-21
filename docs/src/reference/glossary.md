# Glossary

## Context

The active collection of declarations, hypotheses, local names, witnesses, and verified facts.

## Theorem

A proposition with a signature and a complete proof block.

## Lemma

A helper theorem with the same proof and trust semantics as a theorem.

## Corollary

A named consequence presented separately from the theorem or lemma that establishes it.

## Axiom

An explicit trust dependency. `axiom theorem` postulates a proposition; `axiom define` postulates a primitive constant or function signature.

## Sorry

An explicit placeholder trust node in an unfinished proof.

## Transparent Definition

A definition that adds definitional equality and unfolds to an existing expression.

## Specification

A `define` block that describes properties a concept or structure must satisfy.

## Kernel

The trusted implementation of propositions, judgments, natural-deduction rules, equality, and ZFC axioms.

## Proof Object

A canonical checked term recording the kernel steps used in a theorem.

## Trust Closure

The axioms, primitive definitions, transparent definitions, and `sorry` nodes used by a proof.

## Witness

A local name extracted from an existential fact.

## Definite Witness

A name introduced by `let!` only when an `exists!` proof is available. Without an explicit condition, the required condition is `true`.

## Structure

A named predicate describing operations and requirements for a set or object.

## Module

A dotted namespace backed by `.brk` source files.
