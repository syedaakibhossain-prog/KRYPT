use crate::lexer;
use crate::span::Diagnostic;
use crate::token::TokenKind;

pub fn format_source(source: &str) -> Result<String, Diagnostic> {
    let original = lexer::lex(source)?;
    // Comments and continued expressions may use arbitrary indentation. Only
    // the first token of a logical line can establish a new block width.
    let mut start = true;
    let mut statements = original
        .iter()
        .filter_map(|token| match token.kind {
            TokenKind::Newline => {
                start = true;
                None
            }
            TokenKind::Indent | TokenKind::Dedent | TokenKind::Eof => None,
            _ if start => {
                start = false;
                Some(token.span.line)
            }
            _ => None,
        })
        .peekable();

    let normalized = source.replace("\r\n", "\n");
    let mut out_lines: Vec<String> = Vec::new();
    let mut indent_stack: Vec<usize> = vec![0];
    let mut continuation = Vec::new();
    let mut blank_run = 0usize;

    for (index, raw_line) in normalized.lines().enumerate() {
        let trimmed_end = raw_line.trim_end();
        if trimmed_end.trim().is_empty() {
            if !out_lines.is_empty() && blank_run == 0 {
                out_lines.push(String::new());
            }
            blank_run += 1;
            continue;
        }
        blank_run = 0;

        let leading = trimmed_end.bytes().take_while(|&b| b == b' ').count();
        let body = &trimmed_end[leading..];

        let level = if statements.next_if_eq(&(index + 1)).is_some() {
            update_indent(&mut indent_stack, leading);
            continuation.clear();
            indent_stack.len() - 1
        } else if body.starts_with('#') {
            indent_stack.partition_point(|&width| width < leading)
        } else {
            let base = *indent_stack.last().unwrap();
            if leading > base {
                update_indent(&mut continuation, leading);
            } else {
                continuation.clear();
            }
            indent_stack.len() - 1 + continuation.len()
        };
        let formatted_body = if body.starts_with('#') {
            body.to_string()
        } else {
            format_line_body(body)
        };

        out_lines.push(format!("{}{}", "    ".repeat(level), formatted_body));
    }

    while out_lines.last().map_or(false, |l| l.is_empty()) {
        out_lines.pop();
    }

    let mut result = out_lines.join("\n");
    if !result.is_empty() {
        result.push('\n');
    }
    let formatted = lexer::lex(&result)?;
    if original
        .iter()
        .map(|t| &t.kind)
        .ne(formatted.iter().map(|t| &t.kind))
    {
        return Err(Diagnostic::error(
            "formatting would change program tokens or block structure",
            Default::default(),
        ));
    }
    Ok(result)
}

fn update_indent(stack: &mut Vec<usize>, width: usize) {
    while stack.last().is_some_and(|&top| top > width) {
        stack.pop();
    }
    if stack.last() != Some(&width) {
        stack.push(width);
    }
}

fn format_line_body(line: &str) -> String {
    let (code, comment) = split_code_and_comment(line);
    let formatted_code = normalize_code_spacing(code.trim());
    match comment {
        Some(c) if formatted_code.is_empty() => c.to_string(),
        Some(c) => format!("{}  {}", formatted_code, c.trim_end()),
        None => formatted_code,
    }
}

fn split_code_and_comment(line: &str) -> (&str, Option<&str>) {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut escape = false;
    for (i, &b) in bytes.iter().enumerate() {
        if escape {
            escape = false;
            continue;
        }
        if in_str {
            if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        if b == b'"' {
            in_str = true;
        } else if b == b'#' {
            return (&line[..i], Some(&line[i..]));
        }
    }
    (line, None)
}

fn normalize_code_spacing(code: &str) -> String {
    let chars: Vec<char> = code.chars().collect();
    let mut out = String::with_capacity(code.len() + 8);
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];

        // Preserve string literals verbatim
        if ch == '"' {
            out.push('"');
            i += 1;
            while i < chars.len() {
                let c = chars[i];
                out.push(c);
                i += 1;
                if c == '\\' && i < chars.len() {
                    out.push(chars[i]);
                    i += 1;
                } else if c == '"' {
                    break;
                }
            }
            continue;
        }

        // Collapse whitespace runs
        if ch.is_whitespace() {
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if !out.is_empty() && !out.ends_with(['(', '[', '.', ' ']) {
                out.push(' ');
            }
            continue;
        }

        // Multi-char operators: ->, =>, ..=, .., ==, !=, <=, >=, +=, -=, *=, /=
        let next = chars.get(i + 1).copied();
        let next2 = chars.get(i + 2).copied();

        if ch == '-' && next == Some('>') {
            ensure_space_before(&mut out);
            out.push_str("-> ");
            i += 2;
            skip_spaces(&chars, &mut i);
            continue;
        }
        if ch == '=' && next == Some('>') {
            ensure_space_before(&mut out);
            out.push_str("=> ");
            i += 2;
            skip_spaces(&chars, &mut i);
            continue;
        }
        if ch == '.' && next == Some('.') && next2 == Some('=') {
            trim_trailing_space(&mut out);
            out.push_str("..=");
            i += 3;
            skip_spaces(&chars, &mut i);
            continue;
        }
        if ch == '.' && next == Some('.') {
            trim_trailing_space(&mut out);
            out.push_str("..");
            i += 2;
            skip_spaces(&chars, &mut i);
            continue;
        }
        if matches!(ch, '=' | '!' | '<' | '>' | '+' | '-' | '*' | '/') && next == Some('=') {
            ensure_space_before(&mut out);
            out.push(ch);
            out.push('=');
            out.push(' ');
            i += 2;
            skip_spaces(&chars, &mut i);
            continue;
        }
        if ch == '=' {
            ensure_space_before(&mut out);
            out.push_str("= ");
            i += 1;
            skip_spaces(&chars, &mut i);
            continue;
        }
        if matches!(ch, '+' | '/' | '%' | '<' | '>') {
            ensure_space_before(&mut out);
            out.push(ch);
            out.push(' ');
            i += 1;
            skip_spaces(&chars, &mut i);
            continue;
        }
        if ch == '-' {
            if is_unary_context(&out) {
                out.push('-');
                i += 1;
                skip_spaces(&chars, &mut i);
            } else {
                ensure_space_before(&mut out);
                out.push_str("- ");
                i += 1;
                skip_spaces(&chars, &mut i);
            }
            continue;
        }
        if ch == '*' {
            if is_unary_context(&out) {
                out.push('*');
                i += 1;
                skip_spaces(&chars, &mut i);
            } else {
                ensure_space_before(&mut out);
                out.push_str("* ");
                i += 1;
                skip_spaces(&chars, &mut i);
            }
            continue;
        }
        if ch == ',' {
            trim_trailing_space(&mut out);
            out.push(',');
            i += 1;
            skip_spaces(&chars, &mut i);
            if i < chars.len() && !matches!(chars[i], ')' | ']') {
                out.push(' ');
            }
            continue;
        }
        if ch == ':' {
            trim_trailing_space(&mut out);
            out.push(':');
            i += 1;
            skip_spaces(&chars, &mut i);
            if i < chars.len() {
                out.push(' ');
            }
            continue;
        }
        if matches!(ch, '(' | '[') {
            if out.ends_with(' ') && !keep_space_before_open_delim(&out) {
                // Keep space after operators/punctuation and keywords like `in`, `return`, `if`, etc.
                out.pop();
            }
            out.push(ch);
            i += 1;
            skip_spaces(&chars, &mut i);
            continue;
        }
        if matches!(ch, ')' | ']' | '?') {
            trim_trailing_space(&mut out);
            out.push(ch);
            i += 1;
            continue;
        }

        out.push(ch);
        i += 1;
    }

    out.trim_end().to_string()
}

fn ensure_space_before(out: &mut String) {
    if !out.is_empty() && !out.ends_with([' ', '(', '[']) {
        out.push(' ');
    }
}

fn trim_trailing_space(out: &mut String) {
    while out.ends_with(' ') {
        out.pop();
    }
}

fn skip_spaces(chars: &[char], i: &mut usize) {
    while *i < chars.len() && chars[*i].is_whitespace() {
        *i += 1;
    }
}

fn is_unary_context(out: &str) -> bool {
    let trimmed = out.trim_end();
    let Some(last) = trimmed.chars().next_back() else {
        return true;
    };
    if matches!(
        last,
        '=' | '(' | '[' | ',' | ':' | '+' | '-' | '*' | '/' | '%' | '<' | '>' | '&' | '|' | '!'
    ) {
        return true;
    }
    let word = trimmed
        .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    matches!(
        word,
        "return" | "in" | "and" | "or" | "not" | "if" | "elif" | "while" | "match" | "case" | "as"
    )
}

fn keep_space_before_open_delim(out: &str) -> bool {
    let trimmed = out.trim_end();
    let Some(last) = trimmed.chars().next_back() else {
        return false;
    };
    if !last.is_ascii_alphanumeric() && last != '_' && last != ')' && last != ']' {
        return true;
    }
    let word = trimmed
        .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    matches!(
        word,
        "return" | "in" | "and" | "or" | "not" | "if" | "elif" | "while" | "match" | "case" | "as"
    )
}
