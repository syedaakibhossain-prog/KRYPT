//! Source snapshots in deterministic depth-first import order.
use crate::span::{Diagnostic, Span};
use std::sync::Arc;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId(usize);

impl FileId {
    pub const ENTRY: Self = Self(0);
}

#[derive(Debug)]
pub struct SourceFile {
    pub filename: String,
    pub text: Arc<str>,
    /// The entry file's import that first reached this dependency.
    pub entry_import: Option<Span>,
}

#[derive(Default, Debug)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub(crate) fn add(&mut self, file: SourceFile) -> FileId {
        let id = FileId(self.files.len());
        self.files.push(file);
        id
    }

    pub fn file(&self, id: FileId) -> &SourceFile {
        &self.files[id.0]
    }

    pub fn files(&self) -> impl Iterator<Item = (FileId, &SourceFile)> {
        self.files.iter().enumerate().map(|(i, f)| (FileId(i), f))
    }

    pub fn render(&self, diagnostic: &Diagnostic) -> String {
        let file = self.file(diagnostic.span.id.file);
        diagnostic.render(&file.filename, &file.text)
    }

    /// LSP publishes against the open buffer. Never apply a dependency's byte
    /// offsets to that buffer; report its location on the importing line.
    pub fn for_entry(&self, diagnostic: Diagnostic) -> Diagnostic {
        let file = self.file(diagnostic.span.id.file);
        match file.entry_import {
            Some(span) => diagnostic.at_import(&file.filename, span),
            None => diagnostic,
        }
    }
}

impl Diagnostic {
    pub(crate) fn at_import(mut self, filename: &str, import: Span) -> Self {
        self.message = format!(
            "{}:{}:{}: {}",
            filename, self.span.line, self.span.col, self.message
        );
        self.span = import;
        self
    }
}
