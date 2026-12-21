use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::syntax::ast::{
    Declaration, Fixity, IntroducedSymbol, Node, NodeId, OperatorForm, OperatorImport, SourceSpan,
};
use crate::syntax::lexer::Lexer;
use crate::syntax::parser::Parser;
use crate::syntax::token::{FileID, Token, TokenKind, TokenPosition};

use super::names;
use super::{Namespace, ResolutionError, ResolvedProject, SourceModule, SymbolId};

pub(super) type ExportKey = (Namespace, String, Option<OperatorForm>);

#[derive(Clone)]
pub(super) struct ModuleData {
    pub source: SourceModule,
    pub syntax: Node<crate::syntax::ast::AstFile>,
    pub exports: HashMap<ExportKey, SymbolId>,
    pub order: HashMap<NodeId, usize>,
    pub owners: HashMap<NodeId, NodeId>,
    pub imports: HashMap<NodeId, Import>,
}

#[derive(Clone)]
pub(super) enum Import {
    Module { path: String, alias: Option<String> },
    Symbols(Vec<(String, SymbolId)>),
}

trait Provider {
    fn load(&mut self, name: &str) -> Result<Option<SourceModule>, ResolutionError>;
}

struct MemoryProvider {
    sources: HashMap<String, SourceModule>,
}

#[derive(Clone)]
struct SourceData {
    source: SourceModule,
    tokens: Vec<Token>,
    imports: Vec<Node<Declaration>>,
    fixities: HashMap<(String, OperatorForm), Fixity>,
    declarations: HashSet<String>,
}

impl Provider for MemoryProvider {
    fn load(&mut self, name: &str) -> Result<Option<SourceModule>, ResolutionError> {
        Ok(self.sources.get(name).cloned())
    }
}

struct FileProvider<'a> {
    root: &'a Path,
    next_file_id: u32,
}

impl Provider for FileProvider<'_> {
    fn load(&mut self, name: &str) -> Result<Option<SourceModule>, ResolutionError> {
        let mut path = self.root.to_path_buf();
        for component in name.split('.') {
            path.push(component);
        }
        path.set_extension("brk");
        let source = match fs::read_to_string(&path) {
            Ok(source) => source,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error_without_span(
                    "IO",
                    format!("{}: {error}", path.display()),
                ));
            }
        };
        let file_id = FileID(self.next_file_id);
        self.next_file_id = self
            .next_file_id
            .checked_add(1)
            .ok_or_else(|| error_without_span("IO", "too many source files".to_owned()))?;
        Ok(Some(SourceModule {
            name: name.to_owned(),
            file_id,
            source,
        }))
    }
}

pub(super) fn resolve_sources(
    sources: &[SourceModule],
    entries: &[&str],
) -> Result<ResolvedProject, Vec<ResolutionError>> {
    let mut map = HashMap::new();
    let mut file_ids = HashSet::new();
    for source in sources {
        if !valid_module_name(&source.name) {
            return Err(vec![error_without_span(
                "B0001",
                format!("invalid module name `{}`", source.name),
            )]);
        }
        if !file_ids.insert(source.file_id.0) {
            return Err(vec![error_without_span(
                "B0003",
                format!("duplicate file ID {}", source.file_id.0),
            )]);
        }
        if map.insert(source.name.clone(), source.clone()).is_some() {
            return Err(vec![error_without_span(
                "B0003",
                format!("duplicate module `{}`", source.name),
            )]);
        }
    }
    resolve(&mut MemoryProvider { sources: map }, entries)
}

pub(super) fn resolve_project(
    root: &Path,
    entries: &[&str],
) -> Result<ResolvedProject, Vec<ResolutionError>> {
    resolve(
        &mut FileProvider {
            root,
            next_file_id: 0,
        },
        entries,
    )
}

fn resolve(
    provider: &mut impl Provider,
    entries: &[&str],
) -> Result<ResolvedProject, Vec<ResolutionError>> {
    if entries.is_empty() {
        return Err(vec![error_without_span(
            "B0001",
            "at least one entry module is required".to_owned(),
        )]);
    }
    let mut loaded = HashMap::new();
    let mut sources = HashMap::new();
    let mut absent = HashSet::new();
    let mut active = HashSet::new();
    let mut queue = VecDeque::new();
    for entry in entries {
        if !valid_module_name(entry) {
            return Err(vec![error_without_span(
                "B0001",
                format!("invalid module name `{entry}`"),
            )]);
        }
        if !load(provider, entry, &mut loaded, &mut sources, &mut absent)? {
            return Err(vec![error_without_span(
                "B0001",
                format!("module `{entry}` not found"),
            )]);
        }
        if active.insert((*entry).to_owned()) {
            queue.push_back((*entry).to_owned());
        }
    }

    while let Some(module_name) = queue.pop_front() {
        let declarations = loaded[&module_name].syntax.kind.declarations.clone();
        for declaration in declarations {
            let Declaration::Import {
                path,
                alias,
                operator,
            } = &declaration.kind
            else {
                continue;
            };
            let full = path.join(".");
            let module_exists = load(provider, &full, &mut loaded, &mut sources, &mut absent)?;
            if operator.is_some() && !module_exists {
                return Err(vec![error_at(
                    "B0001",
                    format!("module `{full}` not found"),
                    &declaration.span,
                )]);
            }
            let parent = path
                .len()
                .checked_sub(1)
                .filter(|length| *length > 0)
                .map(|length| path[..length].join("."));
            let mut symbols = Vec::new();
            if let Some(parent) = &parent {
                if load(provider, parent, &mut loaded, &mut sources, &mut absent)? {
                    let final_name = path.last().expect("import paths are nonempty");
                    for namespace in [Namespace::Term, Namespace::Proof, Namespace::Label] {
                        let key = (namespace, final_name.clone(), None);
                        if let Some(symbol) = loaded[parent].exports.get(&key) {
                            symbols.push((
                                alias.clone().unwrap_or_else(|| final_name.clone()),
                                symbol.clone(),
                            ));
                        }
                    }
                }
            }
            if module_exists && !symbols.is_empty() {
                return Err(vec![error_at(
                    "B0003",
                    format!("import `{full}` names both a module and a declaration"),
                    &declaration.span,
                )]);
            }
            let (target_module, import) = if let Some(operator) = operator {
                let form = operator.kind.fixity.map(form_of_fixity);
                let mut symbols = Vec::new();
                for candidate in [
                    OperatorForm::Prefix,
                    OperatorForm::Infix,
                    OperatorForm::Postfix,
                ] {
                    if form.is_some_and(|form| form != candidate) {
                        continue;
                    }
                    let key = (
                        Namespace::Operator,
                        operator.kind.operator.clone(),
                        Some(candidate),
                    );
                    if let Some(symbol) = loaded[&full].exports.get(&key) {
                        let name = operator.kind.alias.as_ref().map_or_else(
                            || operator.kind.operator.clone(),
                            |alias| alias.kind.operator.clone(),
                        );
                        symbols.push((name, symbol.clone()));
                    }
                }
                if symbols.is_empty() {
                    return Err(vec![error_at(
                        "B0018",
                        format!(
                            "operator `{}` is not exported by `{full}`",
                            operator.kind.operator
                        ),
                        &operator.span,
                    )]);
                }
                (full, Import::Symbols(symbols))
            } else {
                if module_exists {
                    (
                        full.clone(),
                        Import::Module {
                            path: full,
                            alias: alias.clone(),
                        },
                    )
                } else if !symbols.is_empty() {
                    (
                        parent.expect("declaration import has a parent"),
                        Import::Symbols(symbols),
                    )
                } else {
                    return Err(vec![error_at(
                        "B0001",
                        format!("import `{full}` not found"),
                        &declaration.span,
                    )]);
                }
            };
            let mut prefix = String::new();
            for component in target_module.split('.') {
                if !prefix.is_empty() {
                    if load(provider, &prefix, &mut loaded, &mut sources, &mut absent)?
                        && [Namespace::Term, Namespace::Proof, Namespace::Label]
                            .iter()
                            .any(|namespace| {
                                loaded[&prefix].exports.contains_key(&(
                                    *namespace,
                                    component.to_owned(),
                                    None,
                                ))
                            })
                    {
                        return Err(vec![error_at(
                            "B0003",
                            format!(
                                "import `{prefix}.{component}` names both a module and a declaration"
                            ),
                            &declaration.span,
                        )]);
                    }
                    prefix.push('.');
                }
                prefix.push_str(component);
            }
            if matches!(&import, Import::Module { alias: None, .. }) {
                let mut prefix = String::new();
                for component in target_module.split('.').take(path.len() - 1) {
                    if !prefix.is_empty() {
                        prefix.push('.');
                    }
                    prefix.push_str(component);
                    if load(provider, &prefix, &mut loaded, &mut sources, &mut absent)?
                        && active.insert(prefix.clone())
                    {
                        queue.push_back(prefix.clone());
                    }
                }
            }
            loaded
                .get_mut(&module_name)
                .expect("active module exists")
                .imports
                .insert(declaration.id, import);
            if active.insert(target_module.clone()) {
                queue.push_back(target_module);
            }
        }
    }
    let mut modules: Vec<ModuleData> = active
        .into_iter()
        .map(|name| loaded.remove(&name).expect("active module exists"))
        .collect();
    modules.sort_by(|left, right| left.source.name.cmp(&right.source.name));
    names::resolve(modules)
}

fn load(
    provider: &mut impl Provider,
    name: &str,
    loaded: &mut HashMap<String, ModuleData>,
    sources: &mut HashMap<String, SourceData>,
    absent: &mut HashSet<String>,
) -> Result<bool, Vec<ResolutionError>> {
    if loaded.contains_key(name) {
        return Ok(true);
    }
    if !load_source(provider, name, sources, absent)? {
        return Ok(false);
    }
    let data = sources[name].clone();
    // Imported fixities are needed to parse expressions, so read headers without
    // recursively parsing the imported modules; module cycles are checked later.
    let mut imported_fixities = HashMap::new();
    for declaration in &data.imports {
        let Declaration::Import {
            path,
            operator: Some(operator),
            ..
        } = &declaration.kind
        else {
            continue;
        };
        let target = path.join(".");
        if !load_source(provider, &target, sources, absent)? {
            return Err(vec![error_at(
                "B0001",
                format!("module `{target}` not found"),
                &declaration.span,
            )]);
        }
        let mut prefix = String::new();
        for component in path {
            if !prefix.is_empty() {
                if load_source(provider, &prefix, sources, absent)?
                    && sources[&prefix].declarations.contains(component)
                {
                    return Err(vec![error_at(
                        "B0003",
                        format!(
                            "import `{prefix}.{component}` names both a module and a declaration"
                        ),
                        &declaration.span,
                    )]);
                }
                prefix.push('.');
            }
            prefix.push_str(component);
        }
        let fixities = imported_operator_fixities(&sources[&target].fixities, operator, &target)?;
        imported_fixities.insert(declaration.span.start_char, fixities);
    }
    let syntax = Parser::new(data.tokens)
        .with_imported_fixities(imported_fixities)
        .parse_file_complete()
        .map_err(|error| {
            vec![ResolutionError {
                code: "PARSE",
                message: format!("{:?}", error.kind),
                span: Some(position_span(&error.position)),
            }]
        })?;
    let mut module = ModuleData {
        source: data.source,
        syntax,
        exports: HashMap::new(),
        order: HashMap::new(),
        owners: HashMap::new(),
        imports: HashMap::new(),
    };
    for (index, declaration) in module.syntax.kind.declarations.iter().enumerate() {
        let declaration = match &declaration.kind {
            Declaration::Axiom { declaration } => declaration.as_ref(),
            _ => declaration,
        };
        module.order.insert(declaration.id, index);
        match &declaration.kind {
            Declaration::Define { symbols, label, .. } => {
                for symbol in symbols {
                    module.owners.insert(symbol.id, declaration.id);
                    export_symbol(&mut module.exports, &module.source.name, symbol)?;
                }
                if let Some(label) = label {
                    insert_export(
                        &mut module.exports,
                        &module.source.name,
                        label,
                        Namespace::Proof,
                        None,
                        declaration.id,
                        &declaration.span,
                    )?;
                }
            }
            Declaration::Structure { symbol, .. } => {
                module.owners.insert(symbol.id, declaration.id);
                export_symbol(&mut module.exports, &module.source.name, symbol)?;
            }
            Declaration::Theorem { name, .. } => {
                insert_export(
                    &mut module.exports,
                    &module.source.name,
                    name,
                    Namespace::Proof,
                    None,
                    declaration.id,
                    &declaration.span,
                )?;
            }
            Declaration::Import { .. } | Declaration::Proof { .. } => {}
            Declaration::Axiom { .. } => unreachable!("axioms cannot wrap axioms"),
        }
    }
    loaded.insert(name.to_owned(), module);
    Ok(true)
}

fn load_source(
    provider: &mut impl Provider,
    name: &str,
    sources: &mut HashMap<String, SourceData>,
    absent: &mut HashSet<String>,
) -> Result<bool, Vec<ResolutionError>> {
    if sources.contains_key(name) {
        return Ok(true);
    }
    if absent.contains(name) {
        return Ok(false);
    }
    let source = match provider.load(name).map_err(|error| vec![error])? {
        Some(source) => source,
        None => {
            absent.insert(name.to_owned());
            return Ok(false);
        }
    };
    let tokens = Lexer::lex(&source.source, source.file_id).map_err(|error| {
        vec![ResolutionError {
            code: "LEX",
            message: format!("{:?}", error.kind),
            span: Some(position_span(&error.position)),
        }]
    })?;
    let headers = Parser::new(tokens.clone())
        .scan_headers()
        .map_err(|error| {
            vec![ResolutionError {
                code: "PARSE",
                message: format!("{:?}", error.kind),
                span: Some(position_span(&error.position)),
            }]
        })?;
    let mut exports = HashMap::new();
    let mut fixities = HashMap::new();
    for operator in &headers.operators {
        export_symbol(&mut exports, name, operator)?;
        if let IntroducedSymbol::Operator { operator, fixity } = &operator.kind {
            fixities.insert((operator.clone(), form_of_fixity(*fixity)), *fixity);
        }
    }
    sources.insert(
        name.to_owned(),
        SourceData {
            source,
            tokens,
            imports: headers.imports,
            fixities,
            declarations: headers.declarations,
        },
    );
    Ok(true)
}

fn imported_operator_fixities(
    exports: &HashMap<(String, OperatorForm), Fixity>,
    import: &Node<OperatorImport>,
    module: &str,
) -> Result<Vec<(String, Fixity)>, Vec<ResolutionError>> {
    let form = import.kind.fixity.map(form_of_fixity);
    let fixities: Vec<Fixity> = [
        OperatorForm::Prefix,
        OperatorForm::Infix,
        OperatorForm::Postfix,
    ]
    .into_iter()
    .filter(|candidate| form.is_none_or(|form| form == *candidate))
    .filter_map(|candidate| {
        exports
            .get(&(import.kind.operator.clone(), candidate))
            .copied()
    })
    .collect();
    if fixities.is_empty() {
        return Err(vec![error_at(
            "B0018",
            format!(
                "operator `{}` is not exported by `{module}`",
                import.kind.operator
            ),
            &import.span,
        )]);
    }
    if let Some(alias) = &import.kind.alias {
        if fixities.len() != 1 {
            return Err(vec![error_at(
                "B0018",
                format!(
                    "operator `{}` has multiple forms; select one before overriding it",
                    import.kind.operator
                ),
                &import.span,
            )]);
        }
        if form_of_fixity(fixities[0]) != form_of_fixity(alias.kind.fixity) {
            return Err(vec![error_at(
                "B0018",
                "operator override cannot change its form".to_owned(),
                &alias.span,
            )]);
        }
        Ok(vec![(alias.kind.operator.clone(), alias.kind.fixity)])
    } else {
        Ok(fixities
            .into_iter()
            .map(|fixity| (import.kind.operator.clone(), fixity))
            .collect())
    }
}

fn export_symbol(
    exports: &mut HashMap<ExportKey, SymbolId>,
    module: &str,
    symbol: &Node<IntroducedSymbol>,
) -> Result<(), Vec<ResolutionError>> {
    match &symbol.kind {
        IntroducedSymbol::Identifier(name) => insert_export(
            exports,
            module,
            name,
            Namespace::Term,
            None,
            symbol.id,
            &symbol.span,
        ),
        IntroducedSymbol::Operator { operator, fixity } => insert_export(
            exports,
            module,
            operator,
            Namespace::Operator,
            Some(form_of_fixity(*fixity)),
            symbol.id,
            &symbol.span,
        ),
    }
}

fn insert_export(
    exports: &mut HashMap<ExportKey, SymbolId>,
    module: &str,
    name: &str,
    namespace: Namespace,
    form: Option<OperatorForm>,
    declaration: NodeId,
    span: &SourceSpan,
) -> Result<(), Vec<ResolutionError>> {
    let key = (namespace, name.to_owned(), form);
    if namespace == Namespace::Operator
        && matches!(form, Some(OperatorForm::Infix | OperatorForm::Postfix))
    {
        let other = if form == Some(OperatorForm::Infix) {
            OperatorForm::Postfix
        } else {
            OperatorForm::Infix
        };
        if exports.contains_key(&(namespace, name.to_owned(), Some(other))) {
            return Err(vec![error_at(
                "B0019",
                format!("conflicting trailing operator `{name}`"),
                span,
            )]);
        }
    }
    let symbol = SymbolId {
        module: module.to_owned(),
        node: declaration,
        namespace,
        form,
    };
    if exports.insert(key, symbol).is_some() {
        return Err(vec![error_at(
            "B0003",
            format!("duplicate {namespace:?} declaration `{name}`"),
            span,
        )]);
    }
    Ok(())
}

pub(super) fn form_of_fixity(fixity: Fixity) -> OperatorForm {
    match fixity {
        Fixity::Prefix { .. } => OperatorForm::Prefix,
        Fixity::Infix { .. } => OperatorForm::Infix,
        Fixity::Postfix { .. } => OperatorForm::Postfix,
    }
}

pub(super) fn error_at(code: &'static str, message: String, span: &SourceSpan) -> ResolutionError {
    ResolutionError {
        code,
        message,
        span: Some(span.clone()),
    }
}

fn error_without_span(code: &'static str, message: String) -> ResolutionError {
    ResolutionError {
        code,
        message,
        span: None,
    }
}

fn position_span(position: &TokenPosition) -> SourceSpan {
    SourceSpan {
        file_id: position.file_id,
        start_char: position.index,
        end_char: position.index.saturating_add(position.length),
        start_line: position.line,
        start_column: position.column,
    }
}

fn valid_module_name(name: &str) -> bool {
    !name.is_empty() && name.split('.').all(|part| {
        Lexer::lex(part, FileID(0)).is_ok_and(|tokens| {
            matches!(tokens.as_slice(), [first, last] if matches!(&first.content, TokenKind::Identifier(value) if value == part) && matches!(last.content, TokenKind::Eof))
        })
    })
}
