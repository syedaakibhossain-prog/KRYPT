use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, BufWriter, Write};

use crate::checker::CheckedModule;
use crate::types::Type;

mod json;
mod navigation;

use json::*;

pub struct LspServer {
    docs: HashMap<String, String>,
    shutdown: bool,
}

impl Default for LspServer {
    fn default() -> Self {
        Self::new()
    }
}

impl LspServer {
    pub fn new() -> Self {
        Self {
            docs: HashMap::new(),
            shutdown: false,
        }
    }

    /// Processes one JSON-RPC message string, returning outbound JSON payloads and whether to exit.
    pub fn handle_message(&mut self, msg: &str) -> (Vec<String>, bool) {
        let mut parser = JsonParser::new(msg);
        let Ok(json) = parser.parse_value() else {
            return (
                vec![json_rpc_error(&Json::Null, -32700, "Parse error")],
                false,
            );
        };
        if !parser.finished() {
            return (
                vec![json_rpc_error(&Json::Null, -32700, "Parse error")],
                false,
            );
        }
        let method = json.get("method").and_then(Json::as_str).unwrap_or("");
        let id = json.get("id").cloned();
        let params = json.get("params");

        let mut outbound = Vec::new();
        if self.shutdown && method != "exit" {
            if let Some(req_id) = id {
                outbound.push(json_rpc_error(&req_id, -32600, "Server has shut down"));
            }
            return (outbound, false);
        }
        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    let result = Json::Obj(vec![
                        (
                            "capabilities".to_string(),
                            Json::Obj(vec![
                                (
                                    "textDocumentSync".to_string(),
                                    Json::Num(1.0, "1".to_string()),
                                ),
                                ("hoverProvider".to_string(), Json::Bool(true)),
                                ("documentSymbolProvider".into(), Json::Bool(true)),
                                ("definitionProvider".into(), Json::Bool(true)),
                                ("completionProvider".into(), Json::Obj(vec![])),
                                ("documentFormattingProvider".to_string(), Json::Bool(true)),
                            ]),
                        ),
                        (
                            "serverInfo".to_string(),
                            Json::Obj(vec![
                                ("name".to_string(), Json::Str("kryptc-lsp".to_string())),
                                (
                                    "version".to_string(),
                                    Json::Str(env!("CARGO_PKG_VERSION").to_string()),
                                ),
                            ]),
                        ),
                    ]);
                    outbound.push(json_rpc_response(&req_id, result));
                }
            }
            "initialized" => {}
            "shutdown" => {
                self.shutdown = true;
                if let Some(req_id) = id {
                    outbound.push(json_rpc_response(&req_id, Json::Null));
                }
            }
            "exit" => {
                return (outbound, true);
            }
            "textDocument/didOpen" => {
                if let Some(td) = params.and_then(|p| p.get("textDocument")) {
                    if let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(Json::as_str),
                        td.get("text").and_then(Json::as_str),
                    ) {
                        self.docs.insert(uri.to_string(), text.to_string());
                        outbound.push(publish_diagnostics(uri, text));
                    }
                }
            }
            "textDocument/didChange" => {
                if let Some(p) = params {
                    let uri = p
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(Json::as_str);
                    let text = p
                        .get("contentChanges")
                        .and_then(|c| match c {
                            Json::Arr(items) => items.last(),
                            _ => None,
                        })
                        .and_then(|c| c.get("text"))
                        .and_then(Json::as_str);
                    if let (Some(uri), Some(text)) = (uri, text) {
                        self.docs.insert(uri.to_string(), text.to_string());
                        outbound.push(publish_diagnostics(uri, text));
                    }
                }
            }
            "textDocument/didSave" => {
                if let Some(p) = params {
                    let uri = p
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(Json::as_str);
                    if let Some(uri) = uri {
                        if let Some(text) = p.get("text").and_then(Json::as_str) {
                            self.docs.insert(uri.to_string(), text.to_string());
                        }
                        if let Some(text) = self.docs.get(uri) {
                            outbound.push(publish_diagnostics(uri, text));
                        }
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(Json::as_str)
                {
                    self.docs.remove(uri);
                    outbound.push(empty_diagnostics(uri));
                }
            }
            "textDocument/documentSymbol"
            | "textDocument/definition"
            | "textDocument/completion" => {
                if let Some(req_id) = id {
                    let result = params
                        .and_then(|p| navigation::respond(method, p, &self.docs))
                        .unwrap_or(Json::Null);
                    outbound.push(json_rpc_response(&req_id, result));
                }
            }
            "textDocument/hover" => {
                if let Some(req_id) = id {
                    let result = self.compute_hover(params).unwrap_or(Json::Null);
                    outbound.push(json_rpc_response(&req_id, result));
                }
            }
            "textDocument/formatting" => {
                if let Some(req_id) = id {
                    let result = self
                        .compute_formatting(params)
                        .unwrap_or(Json::Arr(Vec::new()));
                    outbound.push(json_rpc_response(&req_id, result));
                }
            }
            _ => {
                if let Some(req_id) = id {
                    outbound.push(json_rpc_error(&req_id, -32601, "Method not found"));
                }
            }
        }

        (outbound, false)
    }

    fn compute_hover(&self, params: Option<&Json>) -> Option<Json> {
        let p = params?;
        let uri = p.get("textDocument")?.get("uri")?.as_str()?;
        let pos = p.get("position")?;
        let line = pos.get("line")?.as_usize()?;
        let character = pos.get("character")?.as_usize()?;
        let text = self.docs.get(uri)?;
        let offset = lsp_pos_to_offset(text, line, character);

        let checked = check_for_lsp(uri, text).ok()?;
        let hover_text = hover_info_at(&checked, text, offset)?;
        Some(Json::Obj(vec![(
            "contents".to_string(),
            Json::Obj(vec![
                ("kind".to_string(), Json::Str("markdown".to_string())),
                (
                    "value".to_string(),
                    Json::Str(format!("```krypt\n{}\n```", hover_text)),
                ),
            ]),
        )]))
    }

    fn compute_formatting(&self, params: Option<&Json>) -> Option<Json> {
        let p = params?;
        let uri = p.get("textDocument")?.get("uri")?.as_str()?;
        let text = self.docs.get(uri)?;
        let formatted = crate::fmt::format_source(text).ok()?;
        let (end_line, end_char) = offset_to_lsp_pos(text, text.len());
        Some(Json::Arr(vec![Json::Obj(vec![
            (
                "range".to_string(),
                Json::Obj(vec![
                    (
                        "start".to_string(),
                        Json::Obj(vec![
                            ("line".to_string(), Json::Num(0.0, "0".to_string())),
                            ("character".to_string(), Json::Num(0.0, "0".to_string())),
                        ]),
                    ),
                    (
                        "end".to_string(),
                        Json::Obj(vec![
                            (
                                "line".to_string(),
                                Json::Num(end_line as f64, end_line.to_string()),
                            ),
                            (
                                "character".to_string(),
                                Json::Num(end_char as f64, end_char.to_string()),
                            ),
                        ]),
                    ),
                ]),
            ),
            ("newText".to_string(), Json::Str(formatted)),
        ])]))
    }
}

fn empty_diagnostics(uri: &str) -> String {
    Json::Obj(vec![
        ("jsonrpc".to_string(), Json::Str("2.0".to_string())),
        (
            "method".to_string(),
            Json::Str("textDocument/publishDiagnostics".to_string()),
        ),
        (
            "params".to_string(),
            Json::Obj(vec![
                ("uri".to_string(), Json::Str(uri.to_string())),
                ("diagnostics".to_string(), Json::Arr(Vec::new())),
            ]),
        ),
    ])
    .to_json_string()
}

fn check_for_lsp(uri: &str, text: &str) -> Result<CheckedModule, crate::span::Diagnostic> {
    if let Some(path) = uri_to_path(uri) {
        if path.is_file() {
            return crate::check_file_with_override(&path, text);
        }
    }
    crate::check_source(text)
}

fn uri_to_path(uri: &str) -> Option<std::path::PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let mut decoded = Vec::with_capacity(rest.len());
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    decoded.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    let mut decoded = String::from_utf8(decoded).ok()?;
    // Strip leading '/' on Windows drive paths like `/C:/foo`
    if decoded.len() >= 3
        && decoded.starts_with('/')
        && decoded.as_bytes()[1].is_ascii_alphabetic()
        && decoded.as_bytes()[2] == b':'
    {
        decoded.remove(0);
    }
    Some(std::path::PathBuf::from(decoded))
}

fn publish_diagnostics(uri: &str, text: &str) -> String {
    let diags = match check_for_lsp(uri, text) {
        Ok(_) => Vec::new(),
        Err(diag) => {
            let (sl, sc, el, ec) = if diag.span.line > 0 {
                let (sl, sc) = offset_to_lsp_pos(text, diag.span.start);
                let end_byte = diag.span.end.max(diag.span.start + 1).min(text.len());
                let (el, ec) = offset_to_lsp_pos(text, end_byte);
                (sl, sc, el, ec)
            } else {
                (0, 0, 0, 1)
            };
            let msg = match &diag.hint {
                Some(h) => format!("{}\nhelp: {}", diag.message, h),
                None => diag.message,
            };
            vec![Json::Obj(vec![
                (
                    "range".to_string(),
                    Json::Obj(vec![
                        (
                            "start".to_string(),
                            Json::Obj(vec![
                                ("line".to_string(), Json::Num(sl as f64, sl.to_string())),
                                (
                                    "character".to_string(),
                                    Json::Num(sc as f64, sc.to_string()),
                                ),
                            ]),
                        ),
                        (
                            "end".to_string(),
                            Json::Obj(vec![
                                ("line".to_string(), Json::Num(el as f64, el.to_string())),
                                (
                                    "character".to_string(),
                                    Json::Num(ec as f64, ec.to_string()),
                                ),
                            ]),
                        ),
                    ]),
                ),
                ("code".to_string(), Json::Str(diag.code.into())),
                ("severity".to_string(), Json::Num(1.0, "1".to_string())),
                ("source".to_string(), Json::Str("kryptc".to_string())),
                ("message".to_string(), Json::Str(msg)),
            ])]
        }
    };

    Json::Obj(vec![
        ("jsonrpc".to_string(), Json::Str("2.0".to_string())),
        (
            "method".to_string(),
            Json::Str("textDocument/publishDiagnostics".to_string()),
        ),
        (
            "params".to_string(),
            Json::Obj(vec![
                ("uri".to_string(), Json::Str(uri.to_string())),
                ("diagnostics".to_string(), Json::Arr(diags)),
            ]),
        ),
    ])
    .to_json_string()
}

fn hover_info_at(checked: &CheckedModule, text: &str, offset: usize) -> Option<String> {
    let mut best_expr: Option<(usize, &Type)> = None;
    let mut best_let: Option<(usize, &Type)> = None;

    for info in checked
        .mono_fns
        .iter()
        .map(|mf| &mf.info)
        .chain(checked.closures.iter().map(|c| &c.info))
        .chain(checked.spawns.iter().map(|s| &s.info))
    {
        for node in info.expr_types.values() {
            let crate::span::Span { start, end, id, .. } = node.span;
            if id.file != crate::source::FileId::ENTRY {
                continue;
            }
            let ty = &node.ty;
            if start <= offset && offset < end {
                let len = end - start;
                if best_expr.map(|(blen, _)| len < blen).unwrap_or(true) {
                    best_expr = Some((len, ty));
                }
            }
        }
        for node in info.let_types.values() {
            let crate::span::Span { start, end, id, .. } = node.span;
            if id.file != crate::source::FileId::ENTRY {
                continue;
            }
            let ty = &node.ty;
            if start <= offset && offset < end {
                let len = end - start;
                if best_let.map(|(blen, _)| len < blen).unwrap_or(true) {
                    best_let = Some((len, ty));
                }
            }
        }
    }

    if let Some((_, ty)) = best_expr {
        return Some(format!("{}", ty));
    }
    if let Some((_, ty)) = best_let {
        return Some(format!("{}", ty));
    }

    let ident = ident_at_offset(text, offset)?;
    if let Some(sig) = checked.fns.get(&ident) {
        let params: Vec<String> = sig
            .params
            .iter()
            .map(|(n, t)| format!("{}: {}", n, t))
            .collect();
        return Some(format!(
            "def {}({}) -> {}",
            ident,
            params.join(", "),
            sig.return_type
        ));
    }
    if let Some(sinfo) = checked.structs.get(&ident) {
        let fields: Vec<String> = sinfo
            .fields
            .iter()
            .map(|(n, t)| format!("{}: {}", n, t))
            .collect();
        return Some(format!("struct {} {{ {} }}", ident, fields.join(", ")));
    }
    if let Some(einfo) = checked.enums.get(&ident) {
        let variants: Vec<String> = einfo.variants.iter().map(|v| v.name.clone()).collect();
        return Some(format!("enum {} {{ {} }}", ident, variants.join(", ")));
    }
    if checked.dyn_traits.contains_key(&ident) {
        return Some(format!("trait {}", ident));
    }
    None
}

fn ident_at_offset(text: &str, offset: usize) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let idx = offset.min(bytes.len().saturating_sub(1));
    let is_id = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut start = idx;
    if !is_id(bytes[start]) {
        if start > 0 && is_id(bytes[start - 1]) {
            start -= 1;
        } else {
            return None;
        }
    }
    while start > 0 && is_id(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = idx;
    while end < bytes.len() && is_id(bytes[end]) {
        end += 1;
    }
    let word = std::str::from_utf8(&bytes[start..end]).ok()?;
    if word.is_empty() {
        None
    } else {
        Some(word.to_string())
    }
}

fn offset_to_lsp_pos(text: &str, offset: usize) -> (usize, usize) {
    let clamped = offset.min(text.len());
    let mut line = 0usize;
    let mut col = 0usize;
    for (i, ch) in text.char_indices() {
        if i >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += ch.len_utf16();
        }
    }
    (line, col)
}

fn lsp_pos_to_offset(text: &str, target_line: usize, target_char: usize) -> usize {
    let mut line = 0usize;
    let mut col = 0usize;
    for (i, ch) in text.char_indices() {
        if line == target_line && col >= target_char {
            return i;
        }
        if ch == '\n' {
            if line == target_line {
                return i;
            }
            line += 1;
            col = 0;
        } else {
            col += ch.len_utf16();
        }
    }
    text.len()
}

fn read_lsp_frame<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("Content-Length") {
                content_length = val.trim().parse::<usize>().ok();
            }
        }
    }
    let len = content_length.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "missing Content-Length header")
    })?;
    if len > 32 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "LSP frame exceeds 32 MiB",
        ));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    String::from_utf8(buf)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn write_lsp_frame<W: Write>(writer: &mut W, body: &str) -> io::Result<()> {
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    writer.flush()
}

pub fn run_stdio() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    let mut server = LspServer::new();

    while let Some(msg) = read_lsp_frame(&mut reader)? {
        let (responses, should_exit) = server.handle_message(&msg);
        for resp in responses {
            write_lsp_frame(&mut writer, &resp)?;
        }
        if should_exit {
            break;
        }
    }
    Ok(())
}
