use crate::source::FileId;
use std::fmt;

/// File-local parse order. Zero denotes a token or a synthetic location.
/// Clones retain identity; generic instances have separate type tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct NodeId {
    pub file: FileId,
    pub(crate) ordinal: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub id: NodeId,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
}

impl Span {
    pub fn new(start: usize, end: usize, line: usize, col: usize) -> Self {
        Self {
            id: NodeId::default(),
            start,
            end,
            line,
            col,
        }
    }

    pub fn merge(self, other: Span) -> Span {
        debug_assert_eq!(self.id.file, other.id.file);
        Span {
            id: NodeId {
                file: self.id.file,
                ordinal: 0,
            },
            start: self.start.min(other.start),
            end: self.end.max(other.end),
            line: self.line,
            col: self.col,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
    pub hint: Option<String>,
}

impl Diagnostic {
    pub fn error(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span,
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn render(&self, filename: &str, source: &str) -> String {
        let mut out = String::new();
        out.push_str(&format!("error: {}\n", self.message));
        if self.span.line == 0 {
            if let Some(hint) = &self.hint {
                out.push_str(&format!("  help: {}\n", hint));
            }
            return out;
        }

        out.push_str(&format!(
            "  --> {}:{}:{}\n",
            filename, self.span.line, self.span.col
        ));

        if let Some(line_text) = source.lines().nth(self.span.line.saturating_sub(1)) {
            let line_num = self.span.line.to_string();
            let pad = " ".repeat(line_num.len());
            let caret_offset = self.span.col.saturating_sub(1);
            let width = self.span.end.saturating_sub(self.span.start).max(1);
            let carets = "^".repeat(width.min(line_text.len().saturating_sub(caret_offset).max(1)));
            out.push_str(&format!("{} |\n", pad));
            out.push_str(&format!("{} | {}\n", line_num, line_text));
            out.push_str(&format!(
                "{} | {}{}\n",
                pad,
                " ".repeat(caret_offset),
                carets
            ));
        }

        if let Some(hint) = &self.hint {
            out.push_str(&format!("  help: {}\n", hint));
        }

        out
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.span.line > 0 {
            write!(f, "{}:{}: {}", self.span.line, self.span.col, self.message)
        } else {
            write!(f, "{}", self.message)
        }
    }
}
