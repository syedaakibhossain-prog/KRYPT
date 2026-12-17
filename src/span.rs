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
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub hint: Option<String>,
}

impl Diagnostic {
    pub fn error(message: impl Into<String>, span: Span) -> Self {
        Self {
            code: "K0000",
            message: message.into(),
            span,
            hint: None,
        }
    }

    pub fn with_code(mut self, code: &'static str) -> Self {
        self.code = code;
        self
    }

    /// Only suggest an unambiguous nearby ASCII identifier from this scope.
    pub(crate) fn suggest<'a>(
        mut self,
        name: &str,
        candidates: impl Iterator<Item = &'a String>,
    ) -> Self {
        if !(2..=64).contains(&name.len()) {
            return self;
        }
        let threshold = if name.len() < 5 { 1 } else { 2 };
        let mut best = threshold + 1;
        let mut suggestion = None;
        for candidate in candidates {
            if candidate.len().abs_diff(name.len()) > threshold
                || candidate == name
                || !candidate
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                continue;
            }
            let mut row: Vec<usize> = (0..=name.len()).collect();
            for (i, b) in candidate.bytes().enumerate() {
                let mut prev = row[0];
                row[0] = i + 1;
                for (j, a) in name.bytes().enumerate() {
                    let cost = (prev + usize::from(a != b)).min(1 + row[j].min(row[j + 1]));
                    prev = row[j + 1];
                    row[j + 1] = cost;
                }
            }
            let distance = row[name.len()];
            if distance < best {
                best = distance;
                suggestion = Some(candidate);
            } else if distance == best && suggestion != Some(candidate) {
                suggestion = None;
            }
        }
        if let Some(word) = suggestion {
            self.hint = Some(format!("did you mean '{word}'?"));
        }
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn render(&self, filename: &str, source: &str) -> String {
        let mut out = String::new();
        out.push_str(&format!("error: {} [{}]\n", self.message, self.code));
        if self.span.line == 0 {
            if let Some(hint) = &self.hint {
                out.push_str(&format!("  help: {}\n", hint));
            }
            return out;
        }

        let col = source
            .lines()
            .nth(self.span.line - 1)
            .and_then(|line| line.get(..self.span.col.saturating_sub(1)))
            .map(|prefix| prefix.chars().count() + 1)
            .unwrap_or(self.span.col);
        out.push_str(&format!("  --> {}:{}:{}\n", filename, self.span.line, col));

        if let Some(line_text) = source.lines().nth(self.span.line.saturating_sub(1)) {
            let line_num = self.span.line.to_string();
            let pad = " ".repeat(line_num.len());
            let caret_offset = col.saturating_sub(1);
            let width = source
                .get(self.span.start..self.span.end)
                .and_then(|s| s.lines().next())
                .map(|s| s.chars().count())
                .unwrap_or(1);
            let carets = "^".repeat(
                width
                    .min(line_text.chars().count().saturating_sub(caret_offset))
                    .max(1),
            );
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
