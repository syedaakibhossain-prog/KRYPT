use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::ast::{Item, Module};
use crate::lexer;
use crate::parser;
use crate::source::{FileId, SourceFile, SourceMap};
use crate::span::{Diagnostic, Span};
use std::sync::Arc;

#[derive(Debug)]
pub struct LoadError {
    pub filename: String,
    pub source: String,
    pub diagnostic: Diagnostic,
    pub entry_import: Option<Span>,
}

impl LoadError {
    pub(crate) fn for_entry(self) -> Diagnostic {
        match self.entry_import {
            Some(import) => self.diagnostic.at_import(&self.filename, import),
            None => self.diagnostic,
        }
    }

    pub fn render(&self) -> String {
        if self.source.is_empty() {
            format!(
                "error: {}: {} [{}]\n",
                self.filename, self.diagnostic.message, self.diagnostic.code
            )
        } else {
            self.diagnostic.render(&self.filename, &self.source)
        }
    }
}

#[derive(Debug)]
pub struct LoadedProgram {
    pub entry_filename: String,
    pub entry_source: Arc<str>,
    pub sources: SourceMap,
    pub module: Module,
    pub module_aliases: BTreeSet<String>,
}

pub fn load_program(entry_path: &Path) -> Result<LoadedProgram, LoadError> {
    load_program_inner(entry_path, None)
}

pub fn load_program_with_override(
    entry_path: &Path,
    override_entry_source: &str,
) -> Result<LoadedProgram, LoadError> {
    load_program_inner(entry_path, Some(override_entry_source))
}

fn load_program_inner(
    entry_path: &Path,
    override_entry_source: Option<&str>,
) -> Result<LoadedProgram, LoadError> {
    let canonical_entry = fs::canonicalize(entry_path).map_err(|e| LoadError {
        entry_import: None,
        filename: entry_path.display().to_string(),
        source: String::new(),
        diagnostic: Diagnostic::error(
            format!("failed to read '{}': {}", entry_path.display(), e),
            Default::default(),
        ),
    })?;

    let root_dir = canonical_entry
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    let packages = crate::project::find_manifest(&root_dir)
        .and_then(|found| {
            found
                .map(|(dir, m)| crate::project::Packages::resolve(&dir, m))
                .transpose()
        })
        .map_err(|message| LoadError {
            entry_import: None,
            filename: entry_path.display().to_string(),
            source: String::new(),
            diagnostic: Diagnostic::error(message, Span::default()).with_code("K0401"),
        })?
        .unwrap_or_default();
    let mut loader = Loader {
        packages,
        root_dir,
        ..Loader::default()
    };
    loader.load(entry_path, None, None, override_entry_source, None)?;
    expand_std(&mut loader.items, &mut loader.sources)?;
    Ok(LoadedProgram {
        entry_filename: entry_path.display().to_string(),
        entry_source: loader.sources.file(FileId::ENTRY).text.clone(),
        sources: loader.sources,
        module: Module {
            items: loader.items,
        },
        module_aliases: loader.aliases,
    })
}

/// Keep the same loader and node identities for string and filesystem inputs.
pub(crate) fn parse_source(source: &str) -> Result<(Module, SourceMap), Diagnostic> {
    let mut sources = SourceMap::default();
    let entry = sources.add(SourceFile {
        filename: "<input>".into(),
        text: source.into(),
        entry_import: None,
    });
    let mut module = parser::parse(&lexer::lex_file(source, entry)?)?;
    expand_std(&mut module.items, &mut sources).map_err(LoadError::for_entry)?;
    Ok((module, sources))
}

/// Append each bundled package once after collecting user declarations. Package
/// names are dotted, so they cannot alias a filesystem module or local binding.
fn expand_std(items: &mut Vec<Item>, sources: &mut SourceMap) -> Result<(), LoadError> {
    let mut seen = HashSet::new();
    let mut functions = Vec::new();
    for item in items.iter() {
        let Item::Import(imp) = item else { continue };
        let [root, name] = imp.path.as_slice() else {
            continue;
        };
        if root != "std" || !seen.insert(name) {
            continue;
        }
        let Some(text) = crate::stdlib::source(name) else {
            continue;
        };
        let filename = format!("stdlib/{name}.kr");
        let entry_import = sources
            .file(imp.span.id.file)
            .entry_import
            .or(Some(imp.span));
        let id = sources.add(SourceFile {
            filename: filename.clone(),
            text: text.into(),
            entry_import,
        });
        let package = lexer::lex_file(text, id)
            .and_then(|tokens| parser::parse(&tokens))
            .map_err(|diagnostic| LoadError {
                filename: filename.clone(),
                source: text.into(),
                diagnostic,
                entry_import,
            })?;
        for item in package.items {
            let Item::Fn(mut function) = item else {
                return Err(LoadError {
                    filename,
                    source: text.into(),
                    diagnostic: Diagnostic::error(
                        "bundled packages support function declarations only",
                        Default::default(),
                    ),
                    entry_import,
                });
            };
            function.module_ns = Some(format!("std.{name}"));
            functions.push(Item::Fn(function));
        }
    }
    items.extend(functions);
    Ok(())
}

#[derive(Default)]
struct Loader {
    packages: crate::project::Packages,
    root_dir: PathBuf,
    sources: SourceMap,
    visited: HashSet<PathBuf>,
    items: Vec<Item>,
    aliases: BTreeSet<String>,
}

impl Loader {
    fn load(
        &mut self,
        file_path: &Path,
        entry_import: Option<Span>,
        ns: Option<String>,
        override_source: Option<&str>,
        owner: Option<&str>,
    ) -> Result<(), LoadError> {
        let is_entry = entry_import.is_none();
        let canonical = fs::canonicalize(file_path).map_err(|e| LoadError {
            entry_import,
            filename: file_path.display().to_string(),
            source: String::new(),
            diagnostic: Diagnostic::error(
                format!("cannot resolve module '{}': {}", file_path.display(), e),
                Default::default(),
            ),
        })?;

        if !self.visited.insert(canonical.clone()) {
            return Ok(());
        }

        let source: Arc<str> = match override_source {
            Some(s) => Arc::from(s),
            _ => fs::read_to_string(&canonical)
                .map_err(|e| LoadError {
                    entry_import,
                    filename: canonical.display().to_string(),
                    source: String::new(),
                    diagnostic: Diagnostic::error(
                        format!("failed to read module '{}': {}", canonical.display(), e),
                        Default::default(),
                    ),
                })?
                .into(),
        };

        let filename = file_path.display().to_string();
        let id = self.sources.add(SourceFile {
            filename: filename.clone(),
            text: source.clone(),
            entry_import,
        });
        let parsed = lexer::lex_file(&source, id)
            .and_then(|tokens| parser::parse(&tokens))
            .map_err(|d| LoadError {
                entry_import,
                filename: filename.clone(),
                source: source.to_string(),
                diagnostic: d,
            })?;

        let cur_dir = canonical.parent().unwrap_or_else(|| Path::new("."));
        let package_root = self.packages.module_root(owner);

        for item in parsed.items {
            match item {
                Item::Import(imp) => {
                    if imp.path.first().map(|s| s.as_str()) == Some("std") {
                        self.items.push(Item::Import(imp));
                        continue;
                    }
                    let alias = imp.path.last().cloned().unwrap_or_default();
                    self.aliases.insert(alias.clone());
                    let dependency = if imp.path.len() == 1 {
                        self.packages.dependency(owner, &alias)
                    } else {
                        None
                    };
                    let next_owner = if dependency.is_some() {
                        Some(alias.as_str())
                    } else {
                        owner
                    };
                    let target = dependency.or_else(|| resolve_import_path(cur_dir, package_root.as_deref().unwrap_or(&self.root_dir), &imp.path))
                        .ok_or_else(|| LoadError {
                            entry_import,
                            filename: filename.clone(),
                            source: source.to_string(),
                            diagnostic: Diagnostic::error(
                                format!("cannot find module '{}'", imp.path.join(".")),
                                imp.span,
                            ).with_code("K0402").with_hint("Check the module path or declare a local package in [dependencies]."),
                        })?;
                    self.load(
                        &target,
                        entry_import.or(Some(imp.span)),
                        Some(alias.clone()),
                        None,
                        next_owner,
                    )?;
                }
                Item::Fn(mut f) => {
                    if !is_entry && f.name == "main" {
                        continue;
                    }
                    f.module_ns = ns.clone();
                    self.items.push(Item::Fn(f));
                }
                Item::Struct(mut s) => {
                    s.module_ns = ns.clone();
                    self.items.push(Item::Struct(s));
                }
                Item::Enum(mut e) => {
                    e.module_ns = ns.clone();
                    self.items.push(Item::Enum(e));
                }
                other => self.items.push(other),
            }
        }

        Ok(())
    }
}

fn resolve_import_path(cur_dir: &Path, root_dir: &Path, path: &[String]) -> Option<PathBuf> {
    if path.is_empty() {
        return None;
    }
    for base in [cur_dir, root_dir] {
        let mut file_candidate = base.to_path_buf();
        for (i, seg) in path.iter().enumerate() {
            if i + 1 == path.len() {
                file_candidate.push(format!("{}.kr", seg));
            } else {
                file_candidate.push(seg);
            }
        }
        if file_candidate.is_file() {
            return Some(file_candidate);
        }

        let mut mod_candidate = base.to_path_buf();
        for seg in path {
            mod_candidate.push(seg);
        }
        mod_candidate.push("mod.kr");
        if mod_candidate.is_file() {
            return Some(mod_candidate);
        }
    }
    None
}
