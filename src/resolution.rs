mod modules;
mod names;

use std::collections::HashMap;
use std::path::Path;

use crate::syntax::ast::{AstFile, Node, NodeId, OperatorForm, SourceSpan};
use crate::syntax::token::FileID;

#[derive(Debug, Clone)]
pub struct SourceModule {
    pub name: String,
    pub file_id: FileID,
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Namespace {
    Term,
    Operator,
    Proof,
    Label,
    Module,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SymbolId {
    pub module: String,
    /// Syntax node IDs are local to the defining module.
    pub node: NodeId,
    pub namespace: Namespace,
    pub form: Option<OperatorForm>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Symbol(SymbolId),
    Module(String),
    Builtin(String),
    /// Member lookup and its dependency checks require type-directed elaboration.
    DeferredMember,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// Multiple references can share a node, such as a statement with several citations.
    pub node: NodeId,
    pub target: Target,
}

#[derive(Debug, Clone)]
pub struct ResolvedModule {
    pub name: String,
    pub file_id: FileID,
    pub syntax: Node<AstFile>,
    pub bindings: HashMap<NodeId, SymbolId>,
    pub references: Vec<Reference>,
}

#[derive(Debug, Clone)]
pub struct ResolvedProject {
    pub modules: Vec<ResolvedModule>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionError {
    pub code: &'static str,
    pub message: String,
    pub span: Option<SourceSpan>,
}

pub fn resolve_sources(
    sources: &[SourceModule],
    entries: &[&str],
) -> Result<ResolvedProject, Vec<ResolutionError>> {
    modules::resolve_sources(sources, entries)
}

pub fn resolve_project(
    root: &Path,
    entries: &[&str],
) -> Result<ResolvedProject, Vec<ResolutionError>> {
    modules::resolve_project(root, entries)
}
