use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::ast::{Item, Module};
use crate::lexer;
use crate::parser;
use crate::span::Diagnostic;

#[derive(Debug)]
pub struct LoadError {
    pub filename: String,
    pub source: String,
    pub diagnostic: Diagnostic,
}

impl LoadError {
    pub fn render(&self) -> String {
        if self.source.is_empty() {
            format!("error: {}: {}\n", self.filename, self.diagnostic.message)
        } else {
            self.diagnostic.render(&self.filename, &self.source)
        }
    }
}

#[derive(Debug)]
pub struct LoadedProgram {
    pub entry_filename: String,
    pub entry_source: String,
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
        filename: entry_path.display().to_string(),
        source: String::new(),
        diagnostic: Diagnostic::error(
            format!("failed to read '{}': {}", entry_path.display(), e),
            Default::default(),
        ),
    })?;

    let entry_source = match override_entry_source {
        Some(src) => src.to_string(),
        None => fs::read_to_string(&canonical_entry).map_err(|e| LoadError {
            filename: entry_path.display().to_string(),
            source: String::new(),
            diagnostic: Diagnostic::error(
                format!("failed to read '{}': {}", entry_path.display(), e),
                Default::default(),
            ),
        })?,
    };

    let root_dir = canonical_entry
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    let mut visited = HashSet::new();
    let mut items = Vec::new();
    let mut module_aliases = BTreeSet::new();

    load_recursive_with_source(
        &canonical_entry,
        &root_dir,
        true,
        None,
        override_entry_source,
        &mut visited,
        &mut items,
        &mut module_aliases,
    )?;

    Ok(LoadedProgram {
        entry_filename: entry_path.display().to_string(),
        entry_source,
        module: Module { items },
        module_aliases,
    })
}

fn load_recursive_with_source(
    file_path: &Path,
    root_dir: &Path,
    is_entry: bool,
    ns: Option<String>,
    override_source: Option<&str>,
    visited: &mut HashSet<PathBuf>,
    out_items: &mut Vec<Item>,
    module_aliases: &mut BTreeSet<String>,
) -> Result<(), LoadError> {
    let canonical = fs::canonicalize(file_path).map_err(|e| LoadError {
        filename: file_path.display().to_string(),
        source: String::new(),
        diagnostic: Diagnostic::error(
            format!("cannot resolve module '{}': {}", file_path.display(), e),
            Default::default(),
        ),
    })?;

    if !visited.insert(canonical.clone()) {
        return Ok(());
    }

    let source = match override_source {
        Some(s) if is_entry => s.to_string(),
        _ => fs::read_to_string(&canonical).map_err(|e| LoadError {
            filename: canonical.display().to_string(),
            source: String::new(),
            diagnostic: Diagnostic::error(
                format!("failed to read module '{}': {}", canonical.display(), e),
                Default::default(),
            ),
        })?,
    };

    let filename = canonical.display().to_string();
    let tokens = lexer::lex(&source).map_err(|d| LoadError {
        filename: filename.clone(),
        source: source.clone(),
        diagnostic: d,
    })?;
    let parsed = parser::parse(&tokens).map_err(|d| LoadError {
        filename: filename.clone(),
        source: source.clone(),
        diagnostic: d,
    })?;

    let cur_dir = canonical.parent().unwrap_or(root_dir);

    for item in parsed.items {
        match item {
            Item::Import(imp) => {
                if imp.path.first().map(|s| s.as_str()) == Some("std") {
                    out_items.push(Item::Import(imp));
                    continue;
                }
                let alias = imp.path.last().cloned().unwrap_or_default();
                module_aliases.insert(alias.clone());
                let target =
                    resolve_import_path(cur_dir, root_dir, &imp.path).ok_or_else(|| LoadError {
                        filename: filename.clone(),
                        source: source.clone(),
                        diagnostic: Diagnostic::error(
                            format!("cannot find module '{}'", imp.path.join(".")),
                            imp.span,
                        ),
                    })?;
                load_recursive_with_source(
                    &target,
                    root_dir,
                    false,
                    Some(alias),
                    None,
                    visited,
                    out_items,
                    module_aliases,
                )?;
            }
            Item::Fn(mut f) => {
                if !is_entry && f.name == "main" {
                    continue;
                }
                f.module_ns = ns.clone();
                out_items.push(Item::Fn(f));
            }
            Item::Struct(mut s) => {
                s.module_ns = ns.clone();
                out_items.push(Item::Struct(s));
            }
            Item::Enum(mut e) => {
                e.module_ns = ns.clone();
                out_items.push(Item::Enum(e));
            }
            other => out_items.push(other),
        }
    }

    Ok(())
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
