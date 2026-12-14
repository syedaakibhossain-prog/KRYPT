use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, BufWriter, Write};

use crate::checker::CheckedModule;
use crate::types::Type;

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64, String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_usize(&self) -> Option<usize> {
        match self {
            Json::Num(n, _) if *n >= 0.0 => Some(*n as usize),
            _ => None,
        }
    }

    fn to_json_string(&self) -> String {
        match self {
            Json::Null => "null".to_string(),
            Json::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Json::Num(_, raw) => raw.clone(),
            Json::Str(s) => json_escape(s),
            Json::Arr(items) => {
                let parts: Vec<String> = items.iter().map(|i| i.to_json_string()).collect();
                format!("[{}]", parts.join(","))
            }
            Json::Obj(pairs) => {
                let parts: Vec<String> = pairs
                    .iter()
                    .map(|(k, v)| format!("{}:{}", json_escape(k), v.to_json_string()))
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
        }
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'n') => self.expect_literal("null").map(|_| Json::Null),
            Some(b't') => self.expect_literal("true").map(|_| Json::Bool(true)),
            Some(b'f') => self.expect_literal("false").map(|_| Json::Bool(false)),
            Some(b'"') => self.parse_string().map(Json::Str),
            Some(b'[') => self.parse_array(),
            Some(b'{') => self.parse_object(),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            other => Err(format!("unexpected byte {:?} at offset {}", other, self.pos)),
        }
    }

    fn expect_literal(&mut self, lit: &str) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("expected '{}' at offset {}", lit, self.pos))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // '"'
        let mut s = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(s);
            }
            if b == b'\\' {
                self.pos += 1;
                if self.pos >= self.bytes.len() {
                    return Err("unterminated escape".to_string());
                }
                match self.bytes[self.pos] {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'/' => s.push('/'),
                    b'b' => s.push('\u{0008}'),
                    b'f' => s.push('\u{000C}'),
                    b'n' => s.push('\n'),
                    b'r' => s.push('\r'),
                    b't' => s.push('\t'),
                    b'u' => {
                        self.pos += 1;
                        if self.pos + 4 > self.bytes.len() {
                            return Err("invalid unicode escape".to_string());
                        }
                        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                            .map_err(|e| e.to_string())?;
                        let code = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
                        if let Some(ch) = char::from_u32(code) {
                            s.push(ch);
                        }
                        self.pos += 3;
                    }
                    other => s.push(other as char),
                }
                self.pos += 1;
            } else {
                let rest = std::str::from_utf8(&self.bytes[self.pos..]).map_err(|e| e.to_string())?;
                let ch = rest.chars().next().ok_or("eof in string")?;
                s.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("unterminated string".to_string())
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|e| e.to_string())?
            .to_string();
        let val: f64 = raw.parse().map_err(|e: std::num::ParseFloatError| e.to_string())?;
        Ok(Json::Num(val, raw))
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(Json::Arr(items));
            }
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err("expected ',' or ']' in array".to_string()),
            }
        }
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.pos += 1; // '{'
        let mut pairs = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(Json::Obj(pairs));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err("expected ':' in object".to_string());
            }
            self.pos += 1;
            let val = self.parse_value()?;
            pairs.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(pairs));
                }
                _ => return Err("expected ',' or '}' in object".to_string()),
            }
        }
    }
}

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
        let Ok(json) = JsonParser::new(msg).parse_value() else {
            return (Vec::new(), false);
        };
        let method = json.get("method").and_then(Json::as_str).unwrap_or("");
        let id = json.get("id").cloned();
        let params = json.get("params");

        let mut outbound = Vec::new();
        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    let result = Json::Obj(vec![
                        (
                            "capabilities".to_string(),
                            Json::Obj(vec![
                                ("textDocumentSync".to_string(), Json::Num(1.0, "1".to_string())),
                                ("hoverProvider".to_string(), Json::Bool(true)),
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
            "textDocument/hover" => {
                if let Some(req_id) = id {
                    let result = self.compute_hover(params).unwrap_or(Json::Null);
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

        let checked = crate::check_source(text).ok()?;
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
}

fn json_rpc_response(id: &Json, result: Json) -> String {
    Json::Obj(vec![
        ("jsonrpc".to_string(), Json::Str("2.0".to_string())),
        ("id".to_string(), id.clone()),
        ("result".to_string(), result),
    ])
    .to_json_string()
}

fn json_rpc_error(id: &Json, code: i32, message: &str) -> String {
    Json::Obj(vec![
        ("jsonrpc".to_string(), Json::Str("2.0".to_string())),
        ("id".to_string(), id.clone()),
        (
            "error".to_string(),
            Json::Obj(vec![
                (
                    "code".to_string(),
                    Json::Num(code as f64, code.to_string()),
                ),
                ("message".to_string(), Json::Str(message.to_string())),
            ]),
        ),
    ])
    .to_json_string()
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

fn publish_diagnostics(uri: &str, text: &str) -> String {
    let diags = match crate::check_source(text) {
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
    {
        for (&(start, end), ty) in &info.expr_types {
            if start <= offset && offset < end {
                let len = end - start;
                if best_expr.map(|(blen, _)| len < blen).unwrap_or(true) {
                    best_expr = Some((len, ty));
                }
            }
        }
        for (&(start, end), ty) in &info.let_types {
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
