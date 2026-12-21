//! Resolve collected modules into scoped bindings and references.
//!
//! Imports are checked for cycles first. Each module then collects its global
//! names before resolving declaration bodies, and the resulting declaration
//! dependencies are checked for cycles across the project.

use std::collections::{HashMap, HashSet};

use crate::syntax::ast::{
    Declaration, Expression, IntroducedSymbol, Node, NodeId, OperatorForm, Quantifier, SourceSpan,
    Statement, TheoremKind,
};

use super::modules::{Import, ModuleData, error_at, form_of_fixity};
use super::{
    Namespace, Reference, ResolutionError, ResolvedModule, ResolvedProject, SymbolId, Target,
};

// Node IDs are file-local, so graph keys also include the module name.
type DeclarationKey = (String, NodeId);

// Namespaces are separate; an operator's form is part of its lookup key.
#[derive(Default)]
struct Scope {
    terms: HashMap<String, SymbolId>,
    operators: HashMap<(String, OperatorForm), SymbolId>,
    proofs: HashMap<String, SymbolId>,
    labels: HashMap<String, SymbolId>,
    modules: HashMap<String, String>,
}

// A resolver handles one module while consulting exports from all loaded modules.
struct Resolver<'a> {
    modules: &'a HashMap<String, &'a ModuleData>,
    module: &'a ModuleData,
    // The first scope holds globals; later scopes shadow it until popped.
    scopes: Vec<Scope>,
    visible_modules: HashSet<String>,
    bindings: HashMap<NodeId, SymbolId>,
    // Locals remain identifiable after their scope is popped and are not graph nodes.
    locals: HashSet<SymbolId>,
    references: Vec<Reference>,
    dependencies: HashMap<DeclarationKey, HashSet<DeclarationKey>>,
    // References to global symbols add edges from the current declaration.
    owner: Option<DeclarationKey>,
    corollary_order: Option<(String, usize)>,
    corollary_dependencies: HashSet<String>,
    ignore_self_dependency: bool,
    structure_body: bool,
}

pub(super) fn resolve(modules: Vec<ModuleData>) -> Result<ResolvedProject, Vec<ResolutionError>> {
    let index: HashMap<String, &ModuleData> = modules
        .iter()
        .map(|module| (module.source.name.clone(), module))
        .collect();
    let mut module_dependencies: HashMap<DeclarationKey, HashSet<DeclarationKey>> = HashMap::new();
    for module in &modules {
        let key = (module.source.name.clone(), module.syntax.id);
        for target in direct_imports(module, &index) {
            module_dependencies
                .entry(key.clone())
                .or_default()
                .insert((target.clone(), index[&target].syntax.id));
        }
    }
    if let Some(cycle) = find_cycle(&module_dependencies) {
        return Err(vec![ResolutionError {
            code: "B0023",
            message: format!("cyclic module dependency: {}", display_cycle(&cycle)),
            span: Some(index[&cycle[0].0].syntax.span.clone()),
        }]);
    }

    let mut resolved = Vec::new();
    let mut dependencies = HashMap::<DeclarationKey, HashSet<DeclarationKey>>::new();
    for module in &modules {
        let mut resolver = Resolver {
            modules: &index,
            module,
            scopes: vec![Scope::default()],
            visible_modules: HashSet::new(),
            bindings: HashMap::new(),
            locals: HashSet::new(),
            references: Vec::new(),
            dependencies: HashMap::new(),
            owner: None,
            corollary_order: None,
            corollary_dependencies: HashSet::new(),
            ignore_self_dependency: false,
            structure_body: false,
        };
        // Collect the whole module first so acyclic forward references can resolve.
        resolver.collect_globals().map_err(|error| vec![error])?;
        resolver
            .resolve_declarations()
            .map_err(|error| vec![error])?;
        for (key, targets) in resolver.dependencies {
            dependencies.entry(key).or_default().extend(targets);
        }
        resolved.push(ResolvedModule {
            name: module.source.name.clone(),
            file_id: module.source.file_id,
            syntax: module.syntax.clone(),
            bindings: resolver.bindings,
            references: resolver.references,
        });
    }
    if let Some(cycle) = find_cycle(&dependencies) {
        return Err(vec![ResolutionError {
            code: "B0023",
            message: format!("cyclic declaration dependency: {}", display_cycle(&cycle)),
            span: Some(index[&cycle[0].0].syntax.span.clone()),
        }]);
    }
    Ok(ResolvedProject { modules: resolved })
}

impl Resolver<'_> {
    // Install exports and imports in the root scope, preserving the original
    // symbol identity even when an import gives it a different local name.
    fn collect_globals(&mut self) -> Result<(), ResolutionError> {
        for declaration in &self.module.syntax.kind.declarations {
            let inner = match &declaration.kind {
                Declaration::Axiom { declaration } => declaration.as_ref(),
                _ => declaration,
            };
            match &inner.kind {
                Declaration::Define { symbols, label, .. } => {
                    for symbol in symbols {
                        let (name, namespace, form) = introduced_name(&symbol.kind);
                        let target =
                            self.module.exports[&(namespace, name.to_owned(), form)].clone();
                        self.insert(name, target.clone(), &symbol.span)?;
                        self.bindings.insert(symbol.id, target);
                    }
                    if let Some(label) = label {
                        let target =
                            self.module.exports[&(Namespace::Proof, label.clone(), None)].clone();
                        self.insert(label, target.clone(), &inner.span)?;
                        self.bindings.insert(inner.id, target);
                    }
                }
                Declaration::Structure { symbol, .. } => {
                    let (name, namespace, form) = introduced_name(&symbol.kind);
                    let target = self.module.exports[&(namespace, name.to_owned(), form)].clone();
                    self.insert(name, target.clone(), &symbol.span)?;
                    self.bindings.insert(symbol.id, target);
                }
                Declaration::Theorem { name, .. } => {
                    let target =
                        self.module.exports[&(Namespace::Proof, name.clone(), None)].clone();
                    self.insert(name, target.clone(), &inner.span)?;
                    self.bindings.insert(inner.id, target);
                }
                Declaration::Import { operator, .. } => match &self.module.imports[&inner.id] {
                    Import::Symbols(symbols) => {
                        for (name, symbol) in symbols {
                            self.insert(name, symbol.clone(), &inner.span)?;
                            if let Some(alias) = operator
                                .as_ref()
                                .and_then(|operator| operator.kind.alias.as_ref())
                            {
                                self.bindings.insert(alias.id, symbol.clone());
                            }
                            self.record(
                                operator.as_ref().map_or(inner.id, |operator| operator.id),
                                Target::Symbol(symbol.clone()),
                            );
                        }
                    }
                    Import::Module { path, alias } => {
                        // An unaliased dotted import binds its root; an alias binds
                        // the full path directly. Visible prefixes support dot lookup.
                        let (name, target) = match alias {
                            Some(alias) => (alias.clone(), path.clone()),
                            None => {
                                let first = path.split('.').next().expect("nonempty module");
                                (first.to_owned(), first.to_owned())
                            }
                        };
                        let root = self.scopes.first_mut().expect("root scope");
                        if let Some(existing) = root.modules.get(&name) {
                            if existing != &target {
                                return Err(error_at(
                                    "B0003",
                                    format!("duplicate module name `{name}`"),
                                    &inner.span,
                                ));
                            }
                        } else {
                            root.modules.insert(name, target);
                        }
                        self.record(inner.id, Target::Module(path.clone()));
                        let mut prefix = String::new();
                        for component in path.split('.') {
                            if !prefix.is_empty() {
                                prefix.push('.');
                            }
                            prefix.push_str(component);
                            self.visible_modules.insert(prefix.clone());
                        }
                    }
                },
                Declaration::Proof { .. } => {}
                Declaration::Axiom { .. } => unreachable!("axioms cannot wrap axioms"),
            }
        }
        Ok(())
    }

    fn resolve_declarations(&mut self) -> Result<(), ResolutionError> {
        for (index, declaration) in self.module.syntax.kind.declarations.iter().enumerate() {
            let declaration = match &declaration.kind {
                Declaration::Axiom { declaration } => declaration.as_ref(),
                _ => declaration,
            };
            self.corollary_order = None;
            self.corollary_dependencies.clear();
            match &declaration.kind {
                Declaration::Import { .. } => {}
                Declaration::Define {
                    symbols,
                    condition,
                    sources,
                    ..
                } => {
                    self.owner = Some((self.module.source.name.clone(), declaration.id));
                    self.resolve_introduction_condition(condition, symbols)?;
                    self.resolve_sources(sources, declaration.id, &declaration.span)?;
                }
                Declaration::Structure {
                    symbol,
                    concept,
                    parameters,
                    body,
                    ..
                } => {
                    self.owner = Some((self.module.source.name.clone(), declaration.id));
                    self.resolve_term(concept, declaration.id, &declaration.span)?;
                    self.structure_body = true;
                    self.with_scope(|resolver| {
                        // The instance name and parameters are local within the body;
                        // the exported structure symbol remains in the outer scope.
                        let (name, namespace, form) = introduced_name(&symbol.kind);
                        resolver.introduce_name(
                            name,
                            namespace,
                            form,
                            declaration.id,
                            &symbol.span,
                        )?;
                        for parameter in parameters {
                            resolver.introduce(parameter)?;
                        }
                        resolver.resolve_statements(body)
                    })?;
                    self.structure_body = false;
                }
                Declaration::Theorem {
                    kind,
                    signature,
                    proof,
                    ..
                } => {
                    self.owner = Some((self.module.source.name.clone(), declaration.id));
                    if *kind == TheoremKind::Corollary {
                        self.corollary_order = Some((self.module.source.name.clone(), index));
                        self.corollary_dependencies =
                            self.imported_modules(&self.module.source.name);
                    }
                    // Proofs must reintroduce signature assumptions and fixities.
                    self.with_scope(|resolver| resolver.resolve_statements(signature))?;
                    if let Some(proof) = proof {
                        self.with_scope(|resolver| resolver.resolve_statements(proof))?;
                    }
                }
                Declaration::Proof { path, body } => {
                    // A standalone proof contributes dependencies to its theorem,
                    // including when the theorem belongs to another module.
                    self.owner = None;
                    let target =
                        self.resolve_proof_path(path, declaration.id, &declaration.span)?;
                    let Target::Symbol(symbol) = target else {
                        return Err(error_at(
                            "B0024",
                            "standalone proof target must be a theorem".to_owned(),
                            &declaration.span,
                        ));
                    };
                    if symbol.namespace != Namespace::Proof {
                        return Err(error_at(
                            "B0024",
                            "standalone proof target must be a theorem".to_owned(),
                            &declaration.span,
                        ));
                    }
                    self.owner = Some(self.declaration_key(&symbol).expect("theorem is global"));
                    let target_module = self.modules[&symbol.module];
                    let theorem =
                        target_module
                            .syntax
                            .kind
                            .declarations
                            .iter()
                            .find_map(|candidate| {
                                let inner = match &candidate.kind {
                                    Declaration::Axiom { declaration } => declaration.as_ref(),
                                    _ => candidate,
                                };
                                (inner.id == symbol.node).then_some(inner)
                            });
                    match theorem.map(|theorem| &theorem.kind) {
                        Some(Declaration::Theorem {
                            kind: TheoremKind::Corollary,
                            ..
                        }) => {
                            self.corollary_order = target_module
                                .order
                                .get(&symbol.node)
                                .map(|order| (symbol.module.clone(), *order));
                            self.corollary_dependencies = self.imported_modules(&symbol.module);
                        }
                        Some(Declaration::Theorem { .. }) => {}
                        _ => {
                            return Err(error_at(
                                "B0024",
                                "standalone proof target must be a theorem".to_owned(),
                                &declaration.span,
                            ));
                        }
                    }
                    self.with_scope(|resolver| resolver.resolve_statements(body))?;
                }
                Declaration::Axiom { .. } => unreachable!("axioms cannot wrap axioms"),
            }
        }
        self.owner = None;
        Ok(())
    }

    fn resolve_statements(
        &mut self,
        statements: &[Node<Statement>],
    ) -> Result<(), ResolutionError> {
        // Flat introductions extend the current scope; bodies get a child scope.
        for statement in statements {
            match &statement.kind {
                Statement::Suppose {
                    proposition,
                    label,
                    body,
                } => {
                    self.resolve_expression(proposition)?;
                    if let Some(body) = body {
                        self.with_scope(|resolver| {
                            resolver.introduce_label(label, statement.id, &statement.span)?;
                            resolver.resolve_statements(body)
                        })?;
                    } else {
                        self.introduce_label(label, statement.id, &statement.span)?;
                    }
                }
                Statement::Fix {
                    symbols,
                    condition,
                    label,
                    body,
                }
                | Statement::Let {
                    symbols,
                    condition,
                    label,
                    body,
                    ..
                } => {
                    // Witness sources are resolved before the new names are visible.
                    let sources = match &statement.kind {
                        Statement::Let { sources, .. } => sources.as_slice(),
                        _ => &[],
                    };
                    self.resolve_sources(sources, statement.id, &statement.span)?;
                    if let Some(body) = body {
                        self.with_scope(|resolver| {
                            for symbol in symbols {
                                resolver.introduce(symbol)?;
                            }
                            resolver.resolve_expression(condition)?;
                            resolver.introduce_label(label, statement.id, &statement.span)?;
                            resolver.resolve_statements(body)
                        })?;
                    } else {
                        for symbol in symbols {
                            self.introduce(symbol)?;
                        }
                        self.resolve_expression(condition)?;
                        self.introduce_label(label, statement.id, &statement.span)?;
                    }
                }
                Statement::Then {
                    proposition,
                    label,
                    sources,
                } => {
                    self.resolve_expression(proposition)?;
                    self.resolve_sources(sources, statement.id, &statement.span)?;
                    self.introduce_label(label, statement.id, &statement.span)?;
                }
                Statement::Sorry => {}
            }
        }
        Ok(())
    }

    fn resolve_introduction_condition(
        &mut self,
        expression: &Node<Expression>,
        symbols: &[Node<IntroducedSymbol>],
    ) -> Result<(), ResolutionError> {
        // Shared conditions contain synthetic references to the introduced names.
        // Resolve those references without treating them as recursive dependencies.
        let shared_start = symbols.first().map(|symbol| symbol.span.start_char);
        match &expression.kind {
            Expression::And(items)
                if items
                    .first()
                    .is_some_and(|item| Some(item.span.start_char) == shared_start) =>
            {
                self.resolve_introduction_condition(&items[0], symbols)?;
                for item in &items[1..] {
                    self.resolve_expression(item)?;
                }
                Ok(())
            }
            Expression::Infix {
                operator,
                left,
                right,
                ..
            } if Some(left.span.start_char) == shared_start => {
                self.resolve_operator(
                    operator,
                    Some(OperatorForm::Infix),
                    expression.id,
                    &expression.span,
                )?;
                let old = self.ignore_self_dependency;
                self.ignore_self_dependency = true;
                self.resolve_expression(left)?;
                self.ignore_self_dependency = old;
                self.resolve_expression(right)?;
                Ok(())
            }
            Expression::SharedInfix {
                operator,
                left,
                right,
                ..
            } if left
                .first()
                .is_some_and(|item| Some(item.span.start_char) == shared_start) =>
            {
                self.resolve_operator(
                    operator,
                    Some(OperatorForm::Infix),
                    expression.id,
                    &expression.span,
                )?;
                let old = self.ignore_self_dependency;
                self.ignore_self_dependency = true;
                for item in left {
                    self.resolve_expression(item)?;
                }
                self.ignore_self_dependency = old;
                self.resolve_expression(right)?;
                Ok(())
            }
            _ => self.resolve_expression(expression).map(|_| ()),
        }
    }

    fn resolve_expression(
        &mut self,
        expression: &Node<Expression>,
    ) -> Result<Target, ResolutionError> {
        // Most composite expressions resolve their children without naming a
        // module or symbol themselves. Dotted module paths are an exception.
        match &expression.kind {
            Expression::Identifier(name) => {
                self.resolve_term(name, expression.id, &expression.span)
            }
            Expression::Number(_) | Expression::String(_) | Expression::Boolean(_) => {
                Ok(Target::Builtin("literal".to_owned()))
            }
            Expression::OperatorValue { operator, form } => {
                self.resolve_operator(operator, *form, expression.id, &expression.span)
            }
            Expression::Application {
                function,
                arguments,
            } => {
                self.resolve_expression(function)?;
                for argument in arguments {
                    self.resolve_expression(argument)?;
                }
                Ok(Target::DeferredMember)
            }
            Expression::Dot { base, field } => self.resolve_dot(expression, base, field),
            Expression::Tuple(elements)
            | Expression::Set(elements)
            | Expression::And(elements)
            | Expression::Or(elements) => {
                for element in elements {
                    self.resolve_expression(element)?;
                }
                Ok(Target::DeferredMember)
            }
            Expression::SetBuilder {
                variable,
                domain,
                predicate,
            } => {
                if let Some(domain) = domain {
                    self.resolve_expression(domain)?;
                }
                self.with_scope(|resolver| {
                    resolver.introduce_name(
                        variable,
                        Namespace::Term,
                        None,
                        expression.id,
                        &expression.span,
                    )?;
                    resolver.resolve_expression(predicate)?;
                    Ok(())
                })?;
                Ok(Target::DeferredMember)
            }
            Expression::Lambda {
                parameter,
                domain,
                body,
            } => {
                self.resolve_expression(domain)?;
                self.with_scope(|resolver| {
                    resolver.introduce_name(
                        parameter,
                        Namespace::Term,
                        None,
                        expression.id,
                        &expression.span,
                    )?;
                    resolver.resolve_expression(body)?;
                    Ok(())
                })?;
                Ok(Target::DeferredMember)
            }
            Expression::Quantified { .. } => {
                self.resolve_quantified(expression)?;
                Ok(Target::DeferredMember)
            }
            Expression::Implication { left, right } | Expression::Biconditional { left, right } => {
                self.resolve_expression(left)?;
                self.resolve_expression(right)?;
                Ok(Target::DeferredMember)
            }
            Expression::Juxtaposition { left, right } => {
                // Juxtaposition uses the in-scope infix multiplication operator.
                self.resolve_operator(
                    "*",
                    Some(OperatorForm::Infix),
                    expression.id,
                    &expression.span,
                )?;
                self.resolve_expression(left)?;
                self.resolve_expression(right)?;
                Ok(Target::DeferredMember)
            }
            Expression::Infix {
                operator,
                left,
                right,
                ..
            } => {
                self.resolve_operator(
                    operator,
                    Some(OperatorForm::Infix),
                    expression.id,
                    &expression.span,
                )?;
                self.resolve_expression(left)?;
                self.resolve_expression(right)?;
                Ok(Target::DeferredMember)
            }
            Expression::SharedInfix {
                operator,
                left,
                right,
                ..
            } => {
                self.resolve_operator(
                    operator,
                    Some(OperatorForm::Infix),
                    expression.id,
                    &expression.span,
                )?;
                for item in left {
                    self.resolve_expression(item)?;
                }
                self.resolve_expression(right)?;
                Ok(Target::DeferredMember)
            }
            Expression::Prefix { operator, operand }
            | Expression::Postfix { operator, operand } => {
                let form = if matches!(expression.kind, Expression::Prefix { .. }) {
                    OperatorForm::Prefix
                } else {
                    OperatorForm::Postfix
                };
                self.resolve_operator(operator, Some(form), expression.id, &expression.span)?;
                self.resolve_expression(operand)?;
                Ok(Target::DeferredMember)
            }
        }
    }

    fn resolve_quantified(&mut self, expression: &Node<Expression>) -> Result<(), ResolutionError> {
        self.with_scope(|resolver| {
            // The parser expands grouped binders into nested nodes with one span.
            // Keep those binders in one scope; explicitly nested quantifiers recurse.
            let start = expression.span.start_char;
            let mut current = expression;
            loop {
                let Expression::Quantified {
                    quantifier,
                    symbols,
                    body,
                } = &current.kind
                else {
                    break;
                };
                for symbol in symbols {
                    resolver.introduce(symbol)?;
                }
                if *quantifier != Quantifier::ExistsUnique
                    && body.span.start_char == start
                    && matches!(body.kind, Expression::Quantified { .. })
                {
                    current = body;
                } else {
                    resolver.resolve_expression(body)?;
                    break;
                }
            }
            Ok(())
        })
    }

    fn resolve_dot(
        &mut self,
        expression: &Node<Expression>,
        base: &Node<Expression>,
        field: &Node<Expression>,
    ) -> Result<Target, ResolutionError> {
        // Module members can be resolved now; value members need type information.
        let base_target = if let Expression::Identifier(name) = &base.kind {
            if let Some(module) = self.lookup_module(name) {
                if self.lookup_term(name).is_some() {
                    return Err(error_at(
                        "B0003",
                        format!("`{name}` is both a module and a term"),
                        &base.span,
                    ));
                }
                self.record(base.id, Target::Module(module.clone()));
                Target::Module(module)
            } else {
                self.resolve_expression(base)?
            }
        } else {
            self.resolve_expression(base)?
        };
        let Target::Module(module) = base_target else {
            if !matches!(
                field.kind,
                Expression::Identifier(_) | Expression::OperatorValue { .. }
            ) {
                return Err(error_at(
                    "B0004",
                    "member must be a name or operator".to_owned(),
                    &field.span,
                ));
            }
            self.record(expression.id, Target::DeferredMember);
            return Ok(Target::DeferredMember);
        };
        match &field.kind {
            Expression::Identifier(name) => {
                let child = format!("{module}.{name}");
                let nested = self.visible_modules.contains(&child);
                let term = self
                    .modules
                    .get(&module)
                    .and_then(|module| module.exports.get(&(Namespace::Term, name.clone(), None)))
                    .cloned();
                if nested && term.is_some() {
                    return Err(error_at(
                        "B0003",
                        format!("`{child}` is both a module and a declaration"),
                        &field.span,
                    ));
                }
                if nested {
                    let target = Target::Module(child);
                    self.record(expression.id, target.clone());
                    Ok(target)
                } else if let Some(symbol) = term {
                    Ok(self.record_symbol(expression.id, symbol))
                } else {
                    Err(error_at(
                        "B0001",
                        format!("`{name}` is not exported by `{module}`"),
                        &field.span,
                    ))
                }
            }
            Expression::OperatorValue { operator, form } => {
                let module_data = self.modules.get(&module).ok_or_else(|| {
                    error_at("B0001", format!("module `{module}` not found"), &base.span)
                })?;
                let symbol = select_operator(&module_data.exports, operator, *form, &field.span)?;
                Ok(self.record_symbol(expression.id, symbol))
            }
            _ => Err(error_at(
                "B0004",
                "module member must be a name or operator".to_owned(),
                &field.span,
            )),
        }
    }

    fn resolve_sources(
        &mut self,
        sources: &[Vec<String>],
        node: NodeId,
        span: &SourceSpan,
    ) -> Result<(), ResolutionError> {
        for source in sources {
            self.resolve_proof_path(source, node, span)?;
        }
        Ok(())
    }

    fn resolve_proof_path(
        &mut self,
        path: &[String],
        node: NodeId,
        span: &SourceSpan,
    ) -> Result<Target, ResolutionError> {
        // Citations can name a proof or a structure; paths through values retain
        // the resolved base and defer the remaining member lookup.
        let Some(first) = path.first() else {
            return Err(error_at("B0024", "empty proof path".to_owned(), span));
        };
        if path.len() == 1 {
            let proof = self
                .scopes
                .iter()
                .rev()
                .find_map(|scope| scope.proofs.get(first))
                .cloned();
            let structure = self
                .lookup_term(first)
                .filter(|symbol| self.is_structure(symbol));
            let symbol = self.select_proof_source(proof, structure, first, span)?;
            return self.record_proof_source(node, symbol, span);
        }
        if let Some(mut module) = self.lookup_module(first) {
            if self.lookup_term(first).is_some() {
                return Err(error_at(
                    "B0003",
                    format!("`{first}` is both a module and a term"),
                    span,
                ));
            }
            for component in &path[1..path.len() - 1] {
                let child = format!("{module}.{component}");
                let nested = self.visible_modules.contains(&child);
                let term = self
                    .modules
                    .get(&module)
                    .and_then(|module| {
                        module
                            .exports
                            .get(&(Namespace::Term, component.clone(), None))
                    })
                    .cloned();
                if nested && term.is_some() {
                    return Err(error_at(
                        "B0003",
                        format!("`{child}` is both a module and a term"),
                        span,
                    ));
                }
                if let Some(symbol) = term {
                    self.record_symbol(node, symbol);
                    self.record(node, Target::DeferredMember);
                    return Ok(Target::DeferredMember);
                }
                if !nested {
                    return Err(error_at(
                        "B0024",
                        format!("module `{child}` is not imported"),
                        span,
                    ));
                }
                module = child;
            }
            let name = path.last().expect("nonempty path");
            let proof = self
                .modules
                .get(&module)
                .and_then(|module| module.exports.get(&(Namespace::Proof, name.clone(), None)))
                .cloned();
            let structure = self
                .modules
                .get(&module)
                .and_then(|module| module.exports.get(&(Namespace::Term, name.clone(), None)))
                .filter(|symbol| self.is_structure(symbol))
                .cloned();
            let symbol = self.select_proof_source(proof, structure, &path.join("."), span)?;
            self.record_proof_source(node, symbol, span)
        } else if let Some(symbol) = self.lookup_term(first) {
            self.record_symbol(node, symbol);
            let target = Target::DeferredMember;
            self.record(node, target.clone());
            Ok(target)
        } else {
            Err(error_at(
                "B0024",
                format!("unknown proof source `{}`", path.join(".")),
                span,
            ))
        }
    }

    fn is_structure(&self, symbol: &SymbolId) -> bool {
        let Some((module, owner)) = self.declaration_key(symbol) else {
            return false;
        };
        self.modules[&module]
            .syntax
            .kind
            .declarations
            .iter()
            .any(|declaration| {
                let declaration = match &declaration.kind {
                    Declaration::Axiom { declaration } => declaration.as_ref(),
                    _ => declaration,
                };
                declaration.id == owner && matches!(declaration.kind, Declaration::Structure { .. })
            })
    }

    fn select_proof_source(
        &self,
        proof: Option<SymbolId>,
        structure: Option<SymbolId>,
        name: &str,
        span: &SourceSpan,
    ) -> Result<SymbolId, ResolutionError> {
        match (proof, structure) {
            (Some(_), Some(_)) => Err(error_at(
                "B0003",
                format!("ambiguous proof source `{name}`"),
                span,
            )),
            (Some(symbol), None) | (None, Some(symbol)) => Ok(symbol),
            (None, None) => Err(error_at(
                "B0024",
                format!("unknown proof source `{name}`"),
                span,
            )),
        }
    }

    fn resolve_term(
        &mut self,
        name: &str,
        node: NodeId,
        span: &SourceSpan,
    ) -> Result<Target, ResolutionError> {
        if matches!(name, "Set" | "Prop") {
            let target = Target::Builtin(name.to_owned());
            self.record(node, target.clone());
            return Ok(target);
        }
        let symbol = self
            .lookup_term(name)
            .ok_or_else(|| error_at("B0001", format!("undefined identifier `{name}`"), span))?;
        Ok(self.record_symbol(node, symbol))
    }

    fn resolve_operator(
        &mut self,
        name: &str,
        form: Option<OperatorForm>,
        node: NodeId,
        span: &SourceSpan,
    ) -> Result<Target, ResolutionError> {
        if matches!(name, "=" | "!=" | ":" | "!:" | "->") {
            if form.is_some_and(|form| form != OperatorForm::Infix) {
                return Err(error_at(
                    "B0018",
                    format!("built-in operator `{name}` is infix"),
                    span,
                ));
            }
            let target = Target::Builtin(name.to_owned());
            self.record(node, target.clone());
            return Ok(target);
        }
        let mut candidates = Vec::new();
        for candidate in [
            OperatorForm::Prefix,
            OperatorForm::Infix,
            OperatorForm::Postfix,
        ] {
            if form.is_some_and(|form| form != candidate) {
                continue;
            }
            if let Some(symbol) = self.lookup_operator(name, candidate) {
                candidates.push(symbol);
            }
        }
        match candidates.as_slice() {
            [symbol] => Ok(self.record_symbol(node, symbol.clone())),
            [] => Err(error_at(
                "B0018",
                format!("undefined operator `{name}`"),
                span,
            )),
            _ => Err(error_at(
                "B0018",
                format!("ambiguous operator `{name}`; select a form"),
                span,
            )),
        }
    }

    fn lookup_term(&self, name: &str) -> Option<SymbolId> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.terms.get(name))
            .cloned()
    }

    fn lookup_module(&self, name: &str) -> Option<String> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.modules.get(name))
            .cloned()
    }

    fn lookup_operator(&self, name: &str, form: OperatorForm) -> Option<SymbolId> {
        for scope in self.scopes.iter().rev() {
            // Infix and postfix share the trailing position: either shadows both
            // outer trailing forms, even if it is not the requested form.
            if form != OperatorForm::Prefix {
                if let Some(symbol) = scope
                    .operators
                    .get(&(name.to_owned(), OperatorForm::Infix))
                    .or_else(|| {
                        scope
                            .operators
                            .get(&(name.to_owned(), OperatorForm::Postfix))
                    })
                {
                    return (symbol.form == Some(form)).then(|| symbol.clone());
                }
            } else if let Some(symbol) = scope.operators.get(&(name.to_owned(), form)) {
                return Some(symbol.clone());
            }
        }
        None
    }

    fn introduce(&mut self, symbol: &Node<IntroducedSymbol>) -> Result<(), ResolutionError> {
        let (name, namespace, form) = introduced_name(&symbol.kind);
        self.introduce_name(name, namespace, form, symbol.id, &symbol.span)
    }

    fn introduce_name(
        &mut self,
        name: &str,
        namespace: Namespace,
        form: Option<OperatorForm>,
        node: NodeId,
        span: &SourceSpan,
    ) -> Result<(), ResolutionError> {
        let symbol = SymbolId {
            module: self.module.source.name.clone(),
            node,
            namespace,
            form,
        };
        self.insert(name, symbol.clone(), span)?;
        self.locals.insert(symbol.clone());
        self.bindings.insert(node, symbol);
        Ok(())
    }

    fn introduce_label(
        &mut self,
        label: &Option<String>,
        node: NodeId,
        span: &SourceSpan,
    ) -> Result<(), ResolutionError> {
        if let Some(label) = label {
            let namespace = if self.structure_body {
                Namespace::Label
            } else {
                Namespace::Proof
            };
            self.introduce_name(label, namespace, None, node, span)?;
        }
        Ok(())
    }

    fn insert(
        &mut self,
        name: &str,
        symbol: SymbolId,
        span: &SourceSpan,
    ) -> Result<(), ResolutionError> {
        let scope = self.scopes.last_mut().expect("root scope");
        let duplicate = match symbol.namespace {
            Namespace::Term => scope.terms.insert(name.to_owned(), symbol).is_some(),
            Namespace::Proof => scope.proofs.insert(name.to_owned(), symbol).is_some(),
            Namespace::Label => {
                if scope.labels.contains_key(name) || scope.proofs.contains_key(name) {
                    true
                } else {
                    // Structure labels also participate in proof-source lookup.
                    scope.labels.insert(name.to_owned(), symbol.clone());
                    scope.proofs.insert(name.to_owned(), symbol);
                    false
                }
            }
            Namespace::Operator => {
                let form = symbol.form.expect("operator form");
                if form != OperatorForm::Prefix
                    && [OperatorForm::Infix, OperatorForm::Postfix]
                        .iter()
                        .any(|form| scope.operators.contains_key(&(name.to_owned(), *form)))
                {
                    true
                } else {
                    scope
                        .operators
                        .insert((name.to_owned(), form), symbol)
                        .is_some()
                }
            }
            Namespace::Module => unreachable!("modules use module bindings"),
        };
        if duplicate {
            return Err(error_at("B0003", format!("duplicate name `{name}`"), span));
        }
        Ok(())
    }

    fn with_scope<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, ResolutionError>,
    ) -> Result<T, ResolutionError> {
        // Pop even on an error so the surrounding resolver state stays balanced.
        self.scopes.push(Scope::default());
        let result = f(self);
        self.scopes.pop();
        result
    }

    fn declaration_key(&self, symbol: &SymbolId) -> Option<DeclarationKey> {
        if self.locals.contains(symbol) {
            return None;
        }
        let module = self.modules.get(&symbol.module)?;
        // Multiple introduced symbols can belong to one declaration.
        let owner = module
            .owners
            .get(&symbol.node)
            .copied()
            .unwrap_or(symbol.node);
        module
            .order
            .contains_key(&owner)
            .then(|| (symbol.module.clone(), owner))
    }

    fn imported_modules(&self, module: &str) -> HashSet<String> {
        let mut dependencies = HashSet::new();
        let mut pending = vec![module.to_owned()];
        while let Some(module) = pending.pop() {
            for target in direct_imports(self.modules[&module], self.modules) {
                if dependencies.insert(target.clone()) {
                    pending.push(target);
                }
            }
        }
        dependencies
    }

    fn record_symbol(&mut self, node: NodeId, symbol: SymbolId) -> Target {
        if let Some(key) = self.declaration_key(&symbol) {
            if let Some(owner) = &self.owner {
                if !(self.ignore_self_dependency && owner == &key) {
                    self.dependencies
                        .entry(owner.clone())
                        .or_default()
                        .insert(key);
                }
            }
        }
        let target = Target::Symbol(symbol);
        self.record(node, target.clone());
        target
    }

    fn record_proof_source(
        &mut self,
        node: NodeId,
        symbol: SymbolId,
        span: &SourceSpan,
    ) -> Result<Target, ResolutionError> {
        // Global corollary citations must precede the corollary in its module
        // or come from its transitive imports, even in an external proof.
        if let (Some(key), Some((module, limit))) =
            (self.declaration_key(&symbol), &self.corollary_order)
        {
            if (symbol.module == *module
                && self.modules[&symbol.module]
                    .order
                    .get(&key.1)
                    .is_some_and(|order| *order >= *limit))
                || (symbol.module != *module
                    && !self.corollary_dependencies.contains(&symbol.module))
            {
                return Err(error_at(
                    "B0024",
                    "corollaries may cite only previously declared results".to_owned(),
                    span,
                ));
            }
        }
        Ok(self.record_symbol(node, symbol))
    }

    fn record(&mut self, node: NodeId, target: Target) {
        self.references.push(Reference { node, target });
    }
}

fn direct_imports(module: &ModuleData, modules: &HashMap<String, &ModuleData>) -> HashSet<String> {
    let mut dependencies = HashSet::new();
    for import in module.imports.values() {
        let target = match import {
            Import::Module { path, .. } => path,
            Import::Symbols(symbols) => &symbols[0].1.module,
        };
        dependencies.insert(target.clone());
        if matches!(import, Import::Module { alias: None, .. }) {
            // Existing ancestors exposed by a dotted import are dependencies too.
            let mut prefix = String::new();
            let mut parts = target.split('.').peekable();
            while let Some(part) = parts.next() {
                if !prefix.is_empty() {
                    prefix.push('.');
                }
                prefix.push_str(part);
                if parts.peek().is_some()
                    && prefix != module.source.name
                    && modules.contains_key(&prefix)
                {
                    dependencies.insert(prefix.clone());
                }
            }
        }
    }
    dependencies
}

fn introduced_name(symbol: &IntroducedSymbol) -> (&str, Namespace, Option<OperatorForm>) {
    match symbol {
        IntroducedSymbol::Identifier(name) => (name, Namespace::Term, None),
        IntroducedSymbol::Operator { operator, fixity } => {
            (operator, Namespace::Operator, Some(form_of_fixity(*fixity)))
        }
    }
}

fn select_operator(
    exports: &HashMap<(Namespace, String, Option<OperatorForm>), SymbolId>,
    name: &str,
    form: Option<OperatorForm>,
    span: &SourceSpan,
) -> Result<SymbolId, ResolutionError> {
    let candidates: Vec<SymbolId> = [
        OperatorForm::Prefix,
        OperatorForm::Infix,
        OperatorForm::Postfix,
    ]
    .into_iter()
    .filter(|candidate| form.is_none_or(|form| form == *candidate))
    .filter_map(|candidate| {
        exports
            .get(&(Namespace::Operator, name.to_owned(), Some(candidate)))
            .cloned()
    })
    .collect();
    match candidates.as_slice() {
        [symbol] => Ok(symbol.clone()),
        [] => Err(error_at(
            "B0018",
            format!("undefined operator `{name}`"),
            span,
        )),
        _ => Err(error_at(
            "B0018",
            format!("ambiguous operator `{name}`; select a form"),
            span,
        )),
    }
}

fn find_cycle(
    graph: &HashMap<DeclarationKey, HashSet<DeclarationKey>>,
) -> Option<Vec<DeclarationKey>> {
    // Iterative DFS avoids recursion; sorted traversal makes diagnostics stable.
    // Active nodes are on the current path, while done nodes are fully explored.
    let mut done = HashSet::new();
    let mut keys: Vec<_> = graph.keys().cloned().collect();
    keys.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.0.cmp(&right.1.0)));
    for start in keys {
        if done.contains(&start) {
            continue;
        }
        let mut stack = vec![(start.clone(), false)];
        let mut active = HashSet::new();
        let mut path = Vec::new();
        while let Some((node, exiting)) = stack.pop() {
            if exiting {
                active.remove(&node);
                done.insert(node);
                path.pop();
                continue;
            }
            if active.contains(&node) {
                let start = path
                    .iter()
                    .position(|item| item == &node)
                    .expect("active node is in path");
                let mut cycle = path[start..].to_vec();
                cycle.push(node);
                return Some(cycle);
            }
            if done.contains(&node) {
                continue;
            }
            active.insert(node.clone());
            path.push(node.clone());
            stack.push((node.clone(), true));
            if let Some(targets) = graph.get(&node) {
                let mut targets: Vec<_> = targets.iter().cloned().collect();
                targets.sort_by(|left, right| right.0.cmp(&left.0).then(right.1.0.cmp(&left.1.0)));
                stack.extend(targets.into_iter().map(|target| (target, false)));
            }
        }
    }
    None
}

fn display_cycle(cycle: &[DeclarationKey]) -> String {
    cycle
        .iter()
        .map(|(module, node)| format!("{module}#{}", node.0))
        .collect::<Vec<_>>()
        .join(" -> ")
}
