use bourbaki::resolution::{Namespace, SourceModule, Target, resolve_project, resolve_sources};
use bourbaki::syntax::ast::{Associativity, Declaration, Expression, OperatorForm, Statement};
use bourbaki::syntax::token::FileID;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

fn source(name: &str, id: u32, text: &str) -> SourceModule {
    SourceModule {
        name: name.to_owned(),
        file_id: FileID(id),
        source: text.to_owned(),
    }
}

fn error(sources: &[SourceModule], entry: &str) -> String {
    resolve_sources(sources, &[entry]).unwrap_err()[0]
        .code
        .to_owned()
}

#[test]
fn resolves_declarations_imports_aliases_and_qualified_paths() {
    let sources = [
        source("lib", 1, "define x = 1; theorem fact { then true; }"),
        source(
            "main",
            2,
            "import lib; import lib.x as y; import lib.fact; \
             theorem t { then y = lib.x; } proof { then true by fact; then true by lib.fact; }",
        ),
    ];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    assert_eq!(project.modules.len(), 2);
    let module = project
        .modules
        .iter()
        .find(|module| module.name == "main")
        .unwrap();
    assert!(module.references.iter().any(|reference| matches!(
        &reference.target, Target::Symbol(symbol) if symbol.module == "lib" && symbol.namespace == Namespace::Term
    )));
    assert!(module.references.iter().any(|reference| matches!(
        &reference.target, Target::Symbol(symbol) if symbol.module == "lib" && symbol.namespace == Namespace::Proof
    )));
}

#[test]
fn resolves_imports_from_a_module_named_use() {
    let sources = [
        source("use", 1, "define x = 1;"),
        source("main", 2, "import use; theorem t { then use.x = 1; }"),
    ];
    resolve_sources(&sources, &["main"]).unwrap();
}

#[test]
fn resolves_nested_modules_without_a_parent_source_file() {
    let sources = [
        source("math.algebra", 1, "define zero = 0;"),
        source(
            "main",
            2,
            "import math.algebra; theorem t { then math.algebra.zero = 0; }",
        ),
    ];
    resolve_sources(&sources, &["main"]).unwrap();
}

#[test]
fn nested_module_import_exposes_existing_ancestors() {
    let sources = [
        source("a", 1, "define root = 1; theorem fact {}"),
        source("a.b", 2, "define middle = 1;"),
        source("a.b.c", 3, "define leaf = 1;"),
        source(
            "main",
            4,
            "import a.b.c; corollary result { then a.root = a.b.middle; } \
             proof { then a.b.c.leaf = a.root by a.fact; }",
        ),
    ];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    assert_eq!(project.modules.len(), 4);
    let main = project
        .modules
        .iter()
        .find(|module| module.name == "main")
        .unwrap();
    for ancestor in ["a", "a.b"] {
        assert!(main.references.iter().any(|reference| matches!(
            &reference.target, Target::Symbol(symbol) if symbol.module == ancestor
        )));
    }

    let missing_intermediate = [
        source("a", 1, "define root = 1;"),
        source("a.b.c", 2, "define leaf = 1;"),
        source(
            "main",
            3,
            "import a.b.c; theorem t { then a.root = a.b.c.leaf; }",
        ),
    ];
    resolve_sources(&missing_intermediate, &["main"]).unwrap();
}

#[test]
fn ancestor_imports_participate_in_cycle_detection() {
    let cycle = [
        source("a", 1, "import main;"),
        source("a.b", 2, ""),
        source("main", 3, "import a.b;"),
    ];
    assert_eq!(error(&cycle, "main"), "B0023");
    let parent_imports_child = [source("a", 1, "import a.b;"), source("a.b", 2, "")];
    resolve_sources(&parent_imports_child, &["a"]).unwrap();
}

#[test]
fn rejects_ambiguous_or_missing_imports() {
    let sources = [
        source("a", 1, "define b = 1;"),
        source("a.b", 2, ""),
        source("main", 3, "import a.b;"),
    ];
    assert_eq!(error(&sources, "main"), "B0003");
    for parent in ["define b = 1;", "theorem b {}"] {
        for import in ["import a.b.(+);", "import a.b.(infixl 50 +);"] {
            let sources = [
                source("a", 1, parent),
                source("a.b", 2, "axiom define infixl (+) : Set;"),
                source("main", 3, import),
            ];
            assert_eq!(error(&sources, "main"), "B0003");
        }
    }
    for parent in ["define b = 1;", "theorem b {}", "define x = 1 as b;"] {
        let sources = [
            source("a", 1, parent),
            source("a.b", 2, ""),
            source("main", 3, "import a.b.(+);"),
        ];
        assert_eq!(error(&sources, "main"), "B0003");
    }
    let missing = [source("main", 1, "import absent.name;")];
    assert_eq!(error(&missing, "main"), "B0001");
    assert_eq!(error(&missing, "../main"), "B0001");
    assert_eq!(error(&missing, "main//ignored"), "B0001");
}

#[test]
fn rejects_ambiguous_intermediate_module_paths() {
    for parent in ["define b = 1;", "theorem b {}"] {
        for import in [
            "import a.b.c;",
            "import a.b.c as C;",
            "import a.b.c.x;",
            "import a.b.c.(infixl 50 +);",
        ] {
            for intermediate in [None, Some(source("a.b", 2, ""))] {
                let mut sources = vec![
                    source("a", 1, parent),
                    source("a.b.c", 3, "define x = 1; axiom define infixl (+) : Set;"),
                    source("main", 4, import),
                ];
                sources.extend(intermediate);
                assert_eq!(error(&sources, "main"), "B0003", "{parent} {import}");
            }
        }
    }
}

#[test]
fn resolves_operator_imports_and_rejects_ambiguous_values() {
    let library = source(
        "algebra",
        1,
        "axiom define prefix (-) : Set; axiom define infixl (-) : Set;",
    );
    let main = source(
        "main",
        2,
        "import algebra.(prefix 70 -); import algebra.(infixl 50 -); \
         theorem t { fix x : Set; then -x - x = x; }",
    );
    resolve_sources(&[library.clone(), main], &["main"]).unwrap();
    let ambiguous = source(
        "main",
        2,
        "import algebra.(-); theorem t { then (-) = (-); }",
    );
    assert_eq!(error(&[library.clone(), ambiguous], "main"), "B0018");
    let qualified = source(
        "main",
        2,
        "import algebra; theorem t { then algebra.(prefix -) = algebra.(infix -); }",
    );
    resolve_sources(&[library, qualified], &["main"]).unwrap();
}

#[test]
fn resolves_operators_declared_earlier_in_the_same_module() {
    let sources = [source(
        "main",
        1,
        "axiom define infixl 40 (+) : Set; axiom define infixr 70 (^) : Set; \
         theorem t { fix a, b, c, d; then a + b ^ c ^ d; }",
    )];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    let module = &project.modules[0];
    let Declaration::Axiom { declaration } = &module.syntax.kind.declarations[0].kind else {
        panic!("expected axiom");
    };
    let Declaration::Define { symbols, .. } = &declaration.kind else {
        panic!("expected definition");
    };
    let Declaration::Theorem { signature, .. } = &module.syntax.kind.declarations[2].kind else {
        panic!("expected theorem");
    };
    let Statement::Then { proposition, .. } = &signature[1].kind else {
        panic!("expected conclusion");
    };
    assert!(matches!(
        &proposition.kind,
        Expression::Infix { operator, right, .. }
            if operator == "+" && matches!(
                &right.kind,
                Expression::Infix { operator, associativity: Associativity::Right, right, .. }
                    if operator == "^" && matches!(right.kind, Expression::Infix { .. })
            )
    ));
    assert!(module.references.iter().any(|reference| {
        reference.node == proposition.id
            && reference.target == Target::Symbol(module.bindings[&symbols[0].id].clone())
    }));

    let structure = [source(
        "main",
        1,
        "axiom define Kind : Set; define infixl (~) : Kind {} \
         theorem t { fix a, b; then a ~ b; }",
    )];
    resolve_sources(&structure, &["main"]).unwrap();
}

#[test]
fn resolves_parenthesized_structure_operator_parameters() {
    let sources = [source(
        "main",
        1,
        "axiom define Group : Set; define G : Group[(*)] { fix a, b; then a * b; }",
    )];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    let module = &project.modules[0];
    let Declaration::Structure {
        parameters, body, ..
    } = &module.syntax.kind.declarations[1].kind
    else {
        panic!("expected structure");
    };
    let Statement::Then { proposition, .. } = &body[1].kind else {
        panic!("expected conclusion");
    };
    assert!(module.references.iter().any(|reference| {
        reference.node == proposition.id
            && reference.target == Target::Symbol(module.bindings[&parameters[0].id].clone())
    }));
}

#[test]
fn operator_imports_inherit_exported_precedence_and_associativity() {
    let sources = [
        source(
            "algebra",
            1,
            "axiom define infixl 30 (+) : Set; axiom define infixr 70 (^) : Set;",
        ),
        source(
            "main",
            2,
            "import algebra.(+); import algebra.(^); theorem t { fix a, b, c, d; then a + b ^ c ^ d; }",
        ),
    ];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    let main = project
        .modules
        .iter()
        .find(|module| module.name == "main")
        .unwrap();
    let Declaration::Theorem { signature, .. } = &main.syntax.kind.declarations[2].kind else {
        panic!("expected theorem");
    };
    let Statement::Then { proposition, .. } = &signature[1].kind else {
        panic!("expected conclusion");
    };
    let Expression::Infix {
        operator, right, ..
    } = &proposition.kind
    else {
        panic!("expected addition");
    };
    assert_eq!(operator, "+");
    let Expression::Infix {
        operator,
        associativity,
        right,
        ..
    } = &right.kind
    else {
        panic!("expected exponentiation");
    };
    assert_eq!(operator, "^");
    assert_eq!(*associativity, Associativity::Right);
    assert!(matches!(&right.kind, Expression::Infix { operator, .. } if operator == "^"));
}

#[test]
fn operator_imports_can_override_fixity_and_alias_symbol() {
    let sources = [
        source("algebra", 1, "axiom define infixl 80 (+) : Set;"),
        source(
            "main",
            2,
            "import algebra.(+) as infixr 20 (~); theorem t { fix a, b, c; then a ~ b ~ c; }",
        ),
    ];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    let algebra = project
        .modules
        .iter()
        .find(|module| module.name == "algebra")
        .unwrap();
    let original = algebra
        .bindings
        .values()
        .find(|symbol| symbol.namespace == Namespace::Operator)
        .unwrap();
    let main = project
        .modules
        .iter()
        .find(|module| module.name == "main")
        .unwrap();
    let Declaration::Import {
        operator: Some(import),
        ..
    } = &main.syntax.kind.declarations[0].kind
    else {
        panic!("expected operator import");
    };
    let alias = import.kind.alias.as_ref().unwrap();
    assert_eq!(&main.bindings[&alias.id], original);
    let Declaration::Theorem { signature, .. } = &main.syntax.kind.declarations[1].kind else {
        panic!("expected theorem");
    };
    let Statement::Then { proposition, .. } = &signature[1].kind else {
        panic!("expected conclusion");
    };
    let Expression::Infix {
        operator,
        associativity,
        right,
        ..
    } = &proposition.kind
    else {
        panic!("expected infix operator");
    };
    assert_eq!(operator, "~");
    assert_eq!(*associativity, Associativity::Right);
    assert!(matches!(&right.kind, Expression::Infix { operator, .. } if operator == "~"));
    assert!(main.references.iter().any(|reference| {
        reference.node == proposition.id && reference.target == Target::Symbol(original.clone())
    }));

    let unbound_original = source(
        "main",
        2,
        "import algebra.(+) as infixr 20 (~); theorem t { then (+) = (+); }",
    );
    assert_eq!(
        error(&[sources[0].clone(), unbound_original], "main"),
        "B0018"
    );
}

#[test]
fn operator_override_changes_precedence_without_renaming() {
    let sources = [
        source(
            "algebra",
            1,
            "axiom define infixl 80 (+) : Set; axiom define infixl 60 (*) : Set;",
        ),
        source(
            "main",
            2,
            "import algebra.(+) as infixl 50 (+); import algebra.(*); \
             theorem t { fix a, b, c; then a + b * c; }",
        ),
    ];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    let main = project
        .modules
        .iter()
        .find(|module| module.name == "main")
        .unwrap();
    let Declaration::Theorem { signature, .. } = &main.syntax.kind.declarations[2].kind else {
        panic!("expected theorem");
    };
    let Statement::Then { proposition, .. } = &signature[1].kind else {
        panic!("expected conclusion");
    };
    assert!(matches!(
        &proposition.kind,
        Expression::Infix { operator, right, .. }
            if operator == "+" && matches!(&right.kind, Expression::Infix { operator, .. } if operator == "*")
    ));
}

#[test]
fn unannotated_import_inherits_prefix_and_postfix_forms() {
    let sources = [
        source(
            "algebra",
            1,
            "axiom define prefix 70 (!) : Set; axiom define postfix 80 (!) : Set;",
        ),
        source(
            "main",
            2,
            "import algebra.(!); theorem t { fix a; then !a!; }",
        ),
    ];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    let main = project
        .modules
        .iter()
        .find(|module| module.name == "main")
        .unwrap();
    let Declaration::Theorem { signature, .. } = &main.syntax.kind.declarations[1].kind else {
        panic!("expected theorem");
    };
    let Statement::Then { proposition, .. } = &signature[1].kind else {
        panic!("expected conclusion");
    };
    assert!(matches!(
        &proposition.kind,
        Expression::Prefix { operand, .. } if matches!(operand.kind, Expression::Postfix { .. })
    ));
}

#[test]
fn operator_import_selectors_and_overrides_are_checked() {
    let library = source(
        "algebra",
        1,
        "axiom define prefix 70 (-) : Set; axiom define infixr 30 (-) : Set;",
    );
    let selected = source(
        "main",
        2,
        "import algebra.(infixl 199 -); theorem t { fix a, b, c; then a - b - c; }",
    );
    let project = resolve_sources(&[library.clone(), selected], &["main"]).unwrap();
    let main = project
        .modules
        .iter()
        .find(|module| module.name == "main")
        .unwrap();
    let Declaration::Theorem { signature, .. } = &main.syntax.kind.declarations[1].kind else {
        panic!("expected theorem");
    };
    let Statement::Then { proposition, .. } = &signature[1].kind else {
        panic!("expected conclusion");
    };
    assert!(matches!(
        &proposition.kind,
        Expression::Infix { associativity: Associativity::Right, right, .. }
            if matches!(right.kind, Expression::Infix { .. })
    ));

    let ambiguous = source("main", 2, "import algebra.(-) as infixl 50 (~);");
    assert_eq!(error(&[library.clone(), ambiguous], "main"), "B0018");
    let wrong_form = source("main", 2, "import algebra.(prefix -) as infixl 50 (~);");
    assert_eq!(error(&[library.clone(), wrong_form], "main"), "B0018");
    let valid = source(
        "main",
        2,
        "import algebra.(infix -) as infixl 50 (~); theorem t { fix a, b; then a ~ b; }",
    );
    resolve_sources(&[library, valid], &["main"]).unwrap();
}

#[test]
fn imported_fixities_are_local_to_later_source_and_module_cycles_are_rejected() {
    let library = source("algebra", 1, "axiom define infixl 50 (+) : Set;");
    let early = source(
        "main",
        2,
        "theorem t { fix a, b; then a + b; } import algebra.(+);",
    );
    let diagnostics = resolve_sources(&[library.clone(), early], &["main"]).unwrap_err();
    assert_eq!(diagnostics[0].code, "PARSE");
    assert!(diagnostics[0].message.contains("MissingFixity"));
    let only_module = source(
        "main",
        2,
        "import algebra; theorem t { fix a, b; then a + b; }",
    );
    assert_eq!(error(&[library, only_module], "main"), "PARSE");

    let cycle = [
        source("a", 1, "import b.(+); axiom define infixl (*) : Set;"),
        source("b", 2, "import a.(*); axiom define infixl (+) : Set;"),
    ];
    assert_eq!(error(&cycle, "a"), "B0023");
}

#[test]
fn juxtaposition_resolves_to_in_scope_infix_multiplication() {
    let sources = [
        source(
            "algebra",
            1,
            "axiom define prefix (*) : Set; axiom define infixl (*) : Set;",
        ),
        source(
            "main",
            2,
            "import algebra.(*); theorem t { fix a, b; then a b; }",
        ),
    ];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    let algebra = project
        .modules
        .iter()
        .find(|module| module.name == "algebra")
        .unwrap();
    let operator = algebra
        .bindings
        .values()
        .find(|symbol| {
            symbol.namespace == Namespace::Operator && symbol.form == Some(OperatorForm::Infix)
        })
        .unwrap();
    let main = project
        .modules
        .iter()
        .find(|module| module.name == "main")
        .unwrap();
    let Declaration::Theorem { signature, .. } = &main.syntax.kind.declarations[1].kind else {
        panic!("expected theorem");
    };
    let Statement::Then { proposition, .. } = &signature[1].kind else {
        panic!("expected conclusion");
    };
    assert!(matches!(proposition.kind, Expression::Juxtaposition { .. }));
    assert!(main.references.iter().any(|reference| {
        reference.node == proposition.id && reference.target == Target::Symbol(operator.clone())
    }));

    let local = [source(
        "main",
        1,
        "axiom define infixl (*) : Set; theorem t { fix a, b; fix infixr (*); then a b; }",
    )];
    let project = resolve_sources(&local, &["main"]).unwrap();
    let main = &project.modules[0];
    let Declaration::Theorem { signature, .. } = &main.syntax.kind.declarations[1].kind else {
        panic!("expected theorem");
    };
    let Statement::Fix { symbols, .. } = &signature[1].kind else {
        panic!("expected local operator");
    };
    let Statement::Then { proposition, .. } = &signature[2].kind else {
        panic!("expected conclusion");
    };
    assert!(main.references.iter().any(|reference| {
        reference.node == proposition.id
            && reference.target == Target::Symbol(main.bindings[&symbols[0].id].clone())
    }));
}

#[test]
fn juxtaposition_requires_infix_multiplication_and_tracks_dependencies() {
    for text in [
        "theorem t { fix a, b; then a b; }",
        "axiom define prefix (*) : Set; theorem t { fix a, b; then a b; }",
        "axiom define infixl (*) : Set; theorem t { fix a, b; fix postfix (*); then a b; }",
    ] {
        assert_eq!(error(&[source("main", 1, text)], "main"), "B0018");
    }
    let undefined_operand = [source(
        "main",
        1,
        "axiom define infixl (*) : Set; theorem t { fix a; then a missing; }",
    )];
    assert_eq!(error(&undefined_operand, "main"), "B0001");
    let recursive = [source(
        "main",
        1,
        "axiom define a, b : Set; define infixl (*) = a b;",
    )];
    assert_eq!(error(&recursive, "main"), "B0023");
}

#[test]
fn resolves_local_scopes_without_implicit_declarations_or_witness_escape() {
    let valid = [source(
        "main",
        1,
        "theorem t { fix P : Prop; then P; } proof { \
         fix P : Prop; suppose P as h { then P by h; } then P; }",
    )];
    resolve_sources(&valid, &["main"]).unwrap();
    let undeclared = [source("main", 1, "theorem t { suppose P : Prop; then P; }")];
    assert_eq!(error(&undeclared, "main"), "B0001");
    let signature_does_not_leak = [source(
        "main",
        1,
        "theorem t { fix P : Prop; then P; } proof { then P; }",
    )];
    assert_eq!(error(&signature_does_not_leak, "main"), "B0001");
    let witness_escape = [source(
        "main",
        1,
        "theorem t {} proof { let x {} then x = x; }",
    )];
    assert_eq!(error(&witness_escape, "main"), "B0001");
    let label_escape = [source(
        "main",
        1,
        "theorem t {} proof { suppose true as h {} then true by h; }",
    )];
    assert_eq!(error(&label_escape, "main"), "B0024");
}

#[test]
fn detects_duplicate_bindings_but_allows_nested_shadowing() {
    let duplicate = [source(
        "main",
        1,
        "theorem t {} proof { fix x : Set; fix x : Set; }",
    )];
    assert_eq!(error(&duplicate, "main"), "B0003");
    let grouped = [source(
        "main",
        1,
        "theorem t { then forall x, x { true }; }",
    )];
    assert_eq!(error(&grouped, "main"), "B0003");
    let nested = [source(
        "main",
        1,
        "theorem t {} proof { fix x : Set; suppose true { fix x : Set; then x = x; } \
         then forall x { forall x { x = x } }; then x = x; }",
    )];
    resolve_sources(&nested, &["main"]).unwrap();
}

#[test]
fn checks_forward_references_and_cycles() {
    let forward = [source(
        "main",
        1,
        "define x = y; define y = 1; theorem t {} proof { then true by u; } \
         theorem u { then true; }",
    )];
    resolve_sources(&forward, &["main"]).unwrap();
    let cycle = [source("main", 1, "define x = y; define y = x;")];
    assert_eq!(error(&cycle, "main"), "B0023");
    let proof_cycle = [source(
        "main",
        1,
        "theorem t {} proof { then true by u; } theorem u {} proof { then true by t; }",
    )];
    assert_eq!(error(&proof_cycle, "main"), "B0023");
    let corollary = [source(
        "main",
        1,
        "corollary c {} proof { then true by later; } theorem later { then true; }",
    )];
    assert_eq!(error(&corollary, "main"), "B0024");
    let module_cycle = [source("a", 1, "import b;"), source("b", 2, "import a;")];
    assert_eq!(error(&module_cycle, "a"), "B0023");
}

#[test]
fn defers_value_members_but_resolves_the_base() {
    let sources = [source(
        "main",
        1,
        "theorem t {} proof { fix value; then value.member = value.member; then true by value.fact; }",
    )];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    assert!(
        project.modules[0]
            .references
            .iter()
            .any(|reference| reference.target == Target::DeferredMember)
    );
    let undefined = [source(
        "main",
        1,
        "theorem t { then value.member = value.member; }",
    )];
    assert_eq!(error(&undefined, "main"), "B0001");
}

#[test]
fn records_imports_and_dependencies_of_deferred_proof_members() {
    let sources = [
        source("lib", 1, "define value = 1;"),
        source(
            "main",
            2,
            "import lib.value; theorem t {} proof { then true by value.fact; }",
        ),
    ];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    let main = project
        .modules
        .iter()
        .find(|module| module.name == "main")
        .unwrap();
    let value_references = main.references.iter().filter(|reference| matches!(
        &reference.target, Target::Symbol(symbol) if symbol.module == "lib" && symbol.namespace == Namespace::Term
    )).count();
    assert_eq!(value_references, 2);

    let cycle = [source(
        "main",
        1,
        "define value with true by t; theorem t {} proof { then true by value.fact; }",
    )];
    assert_eq!(error(&cycle, "main"), "B0023");
}

#[test]
fn resolves_definition_labels_and_qualified_deferred_members() {
    let sources = [
        source("lib", 1, "define value = 1 as value_fact;"),
        source(
            "main",
            2,
            "import lib; import lib.value_fact; theorem t {} proof { then true by value_fact, lib.value.fact; }",
        ),
    ];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    let main = project
        .modules
        .iter()
        .find(|module| module.name == "main")
        .unwrap();
    assert!(main.references.iter().any(|reference| matches!(
        &reference.target, Target::Symbol(symbol) if symbol.module == "lib" && symbol.namespace == Namespace::Term
    )));
    assert!(
        main.references
            .iter()
            .any(|reference| reference.target == Target::DeferredMember)
    );
    let invalid = [source("main", 1, "define value = 1 as fact; proof fact {}")];
    assert_eq!(error(&invalid, "main"), "B0024");
}

#[test]
fn resolves_structure_labels_and_structure_proof_sources() {
    let sources = [
        source(
            "lib",
            1,
            "axiom define Kind : Set; define G : Kind { then G : Set as law; then G : Set by law; }",
        ),
        source(
            "main",
            2,
            "import lib; import lib.G; theorem t {} proof { then true by G, lib.G; }",
        ),
    ];
    let project = resolve_sources(&sources, &["main"]).unwrap();
    let lib = project
        .modules
        .iter()
        .find(|module| module.name == "lib")
        .unwrap();
    assert!(
        lib.bindings
            .values()
            .any(|symbol| symbol.namespace == Namespace::Label)
    );
    assert!(lib.references.iter().any(|reference| matches!(
        &reference.target, Target::Symbol(symbol) if symbol.namespace == Namespace::Label
    )));

    let structure = lib
        .syntax
        .kind
        .declarations
        .iter()
        .find(|declaration| matches!(declaration.kind, Declaration::Structure { .. }))
        .unwrap();
    let Declaration::Structure { symbol, .. } = &structure.kind else {
        unreachable!()
    };
    let instance = &lib.bindings[&structure.id];
    assert_ne!(instance, &lib.bindings[&symbol.id]);
    assert!(
        lib.references
            .iter()
            .any(|reference| reference.target == Target::Symbol(instance.clone()))
    );
    let non_theorem = [source(
        "main",
        1,
        "axiom define Kind : Set; define G : Kind {} proof G {}",
    )];
    assert_eq!(error(&non_theorem, "main"), "B0024");
}

#[test]
fn checks_cross_module_standalone_corollary_order() {
    let sources = [
        source("lib", 1, "corollary c {} theorem later {}"),
        source(
            "main",
            2,
            "import lib; proof lib.c { then true by lib.later; }",
        ),
    ];
    assert_eq!(error(&sources, "main"), "B0024");
    let newer_module = [
        source("lib", 1, "corollary c {}"),
        source(
            "main",
            2,
            "import lib; theorem later {} proof lib.c { then true by later; }",
        ),
    ];
    assert_eq!(error(&newer_module, "main"), "B0024");
    let dependency = [
        source("base", 1, "theorem earlier {}"),
        source("lib", 2, "import base; corollary c {}"),
        source(
            "main",
            3,
            "import lib; import base; proof lib.c { then true by base.earlier; }",
        ),
    ];
    resolve_sources(&dependency, &["main"]).unwrap();
}

#[test]
fn corollary_structure_sources_must_precede_the_result() {
    let later = [source(
        "main",
        1,
        "axiom define Kind : Set; corollary c {} proof { then true by G; } define G : Kind {}",
    )];
    assert_eq!(error(&later, "main"), "B0024");
    let earlier = [source(
        "main",
        1,
        "axiom define Kind : Set; define G : Kind {} corollary c {} proof { then true by G; }",
    )];
    resolve_sources(&earlier, &["main"]).unwrap();
    let later_term = [source(
        "main",
        1,
        "corollary c { then x = x; } define x = 1;",
    )];
    resolve_sources(&later_term, &["main"]).unwrap();
    let other_module = [
        source("lib", 1, "corollary c {}"),
        source(
            "main",
            2,
            "import lib; axiom define Kind : Set; define G : Kind {} proof lib.c { then true by G; }",
        ),
    ];
    assert_eq!(error(&other_module, "main"), "B0024");
    let qualified_later = [
        source(
            "lib",
            1,
            "axiom define Kind : Set; corollary c {} define G : Kind {}",
        ),
        source("main", 2, "import lib; proof lib.c { then true by lib.G; }"),
    ];
    assert_eq!(error(&qualified_later, "main"), "B0024");
    let qualified_earlier = [
        source(
            "lib",
            1,
            "axiom define Kind : Set; define G : Kind {} corollary c {}",
        ),
        source("main", 2, "import lib; proof lib.c { then true by lib.G; }"),
    ];
    resolve_sources(&qualified_earlier, &["main"]).unwrap();
}

#[test]
fn rejects_invalid_deferred_members_and_ambiguous_proof_roots() {
    let invalid = [source(
        "main",
        1,
        "theorem t { fix x; then x.(missing[1]); }",
    )];
    assert_eq!(error(&invalid, "main"), "B0004");
    let sources = [
        source("lib", 1, "theorem fact {}"),
        source(
            "main",
            2,
            "import lib; define lib = 1; theorem t {} proof { then true by lib.fact; }",
        ),
    ];
    assert_eq!(error(&sources, "main"), "B0003");
}

#[test]
fn resolves_deep_member_chains_with_a_bounded_stack() {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            let chain = format!("value{}", ".member".repeat(120));
            let text = format!("theorem t {{ fix value; then {chain}; }}");
            resolve_sources(&[source("main", 1, &text)], &["main"]).unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn loads_module_files_from_an_explicit_root() {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "bourbaki-resolution-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("math")).unwrap();
    fs::write(root.join("math.brk"), "define one = 1;").unwrap();
    fs::write(
        root.join("math/algebra.brk"),
        "define zero = 0; axiom define infixr 55 (^) : Set;",
    )
    .unwrap();
    fs::write(
        root.join("main.brk"),
        "import math.algebra; import math.algebra.(^); \
         theorem t { fix a, b, c; then a ^ b ^ c = math.one; }",
    )
    .unwrap();
    let result = resolve_project(&root, &["main"]);
    fs::remove_file(root.join("math.brk")).unwrap();
    fs::remove_file(root.join("math/algebra.brk")).unwrap();
    fs::remove_file(root.join("main.brk")).unwrap();
    fs::remove_dir(root.join("math")).unwrap();
    fs::remove_dir(root).unwrap();
    assert_eq!(result.unwrap().modules.len(), 3);
}
