use super::{lsp_pos_to_offset, offset_to_lsp_pos, Json};
use crate::span::Span;
use crate::token::TokenKind;
use std::collections::HashMap;

struct Symbol<'a> {
    name: &'a str,
    span: Span,
    kind: usize,
    completion: usize,
}

fn number(n: usize) -> Json {
    Json::Num(n as f64, n.to_string())
}

fn position(text: &str, offset: usize) -> Json {
    let (line, character) = offset_to_lsp_pos(text, offset);
    Json::Obj(vec![
        ("line".into(), number(line)),
        ("character".into(), number(character)),
    ])
}

fn location(text: &str, uri: &str, span: Span) -> Json {
    let range = Json::Obj(vec![
        ("start".into(), position(text, span.start)),
        ("end".into(), position(text, span.end)),
    ]);
    Json::Obj(vec![
        ("uri".into(), Json::Str(uri.into())),
        ("range".into(), range),
    ])
}

// Token-based indexing keeps declarations available during parser/type errors.
pub(super) fn respond(method: &str, params: &Json, docs: &HashMap<String, String>) -> Option<Json> {
    use TokenKind::*;
    let uri = params.get("textDocument")?.get("uri")?.as_str()?;
    let text = docs.get(uri)?;
    let tokens = crate::lexer::lex(text).unwrap_or_default();
    let mut symbols = Vec::new();
    let mut depth = 0usize;
    for pair in tokens.windows(2) {
        let (kind, completion) = match pair[0].kind {
            Indent => {
                depth += 1;
                continue;
            }
            Dedent => {
                depth = depth.saturating_sub(1);
                continue;
            }
            Def => (12, 3),
            Struct => (23, 22),
            Enum => (10, 13),
            Trait => (11, 8),
            _ => continue,
        };
        if depth != 0 {
            continue;
        }
        if let Ident(name) = &pair[1].kind {
            symbols.push(Symbol {
                name,
                span: pair[1].span,
                kind,
                completion,
            });
        }
    }
    match method {
        "textDocument/documentSymbol" => Some(Json::Arr(
            symbols
                .iter()
                .map(|s| {
                    Json::Obj(vec![
                        ("name".into(), Json::Str(s.name.into())),
                        ("kind".into(), number(s.kind)),
                        ("location".into(), location(text, uri, s.span)),
                    ])
                })
                .collect(),
        )),
        "textDocument/completion" => {
            let item = |name: &str, kind| {
                Json::Obj(vec![
                    ("label".into(), Json::Str(name.into())),
                    ("kind".into(), number(kind)),
                ])
            };
            let mut items: Vec<_> = symbols.iter().map(|s| item(s.name, s.completion)).collect();
            items.extend(
                [
                    "def", "let", "mut", "struct", "enum", "impl", "trait", "if", "else", "elif",
                    "while", "for", "return", "import", "match", "case", "parallel", "spawn",
                    "unsafe", "break", "continue", "in", "true", "false", "and", "or", "not", "as",
                    "dyn", "self", "extern", "fn",
                ]
                .iter()
                .map(|s| item(s, 14)),
            );
            Some(Json::Arr(items))
        }
        _ => {
            let pos = params.get("position")?;
            let offset = lsp_pos_to_offset(
                text,
                pos.get("line")?.as_usize()?,
                pos.get("character")?.as_usize()?,
            );
            let i = tokens
                .iter()
                .position(|t| t.span.start <= offset && offset < t.span.end)?;
            let Ident(name) = &tokens[i].kind else {
                return None;
            };
            if i > 0 && matches!(tokens[i - 1].kind, Dot) {
                return None;
            }
            let mut found = symbols.iter().filter(|s| s.name == name);
            let symbol = found.next()?;
            if found.next().is_some() {
                return None;
            }
            if symbol.kind == 12
                && symbol.span != tokens[i].span
                && !matches!(tokens.get(i + 1).map(|t| &t.kind), Some(LParen | LBracket))
            {
                return None;
            }
            Some(location(text, uri, symbol.span))
        }
    }
}
