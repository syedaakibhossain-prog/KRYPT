use crate::source::FileId;
use crate::span::{Diagnostic, Span};
use crate::token::{Token, TokenKind};

pub fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    lex_file(source, FileId::ENTRY)
}

pub(crate) fn lex_file(source: &str, file: FileId) -> Result<Vec<Token>, Diagnostic> {
    let mut tokens = Lexer::new(source).tokenize().map_err(|mut d| {
        d.code = "K0100";
        d.span.id.file = file;
        d
    })?;
    for token in &mut tokens {
        token.span.id.file = file;
    }
    Ok(tokens)
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: usize,
    col: usize,
    indent_stack: Vec<usize>,
    paren_depth: usize,
    at_line_start: bool,
    tokens: Vec<Token>,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            line: 1,
            col: 1,
            indent_stack: vec![0],
            paren_depth: 0,
            at_line_start: true,
            tokens: Vec::new(),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_next(&self) -> Option<u8> {
        self.bytes.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(b)
    }

    fn tokenize(&mut self) -> Result<Vec<Token>, Diagnostic> {
        while self.pos < self.bytes.len() {
            if self.at_line_start && self.paren_depth == 0 {
                self.handle_indentation()?;
                if self.pos >= self.bytes.len() {
                    break;
                }
            }

            let b = match self.peek() {
                Some(b) => b,
                None => break,
            };

            if b == b' ' || b == b'\t' || b == b'\r' {
                self.advance();
                continue;
            }

            if b == b'#' {
                while let Some(c) = self.peek() {
                    if c == b'\n' {
                        break;
                    }
                    self.advance();
                }
                continue;
            }

            if b == b'\n' {
                let start = self.pos;
                let line = self.line;
                let col = self.col;
                self.advance();
                if self.paren_depth == 0 {
                    if !matches!(
                        self.tokens.last().map(|t| &t.kind),
                        Some(TokenKind::Newline | TokenKind::Indent | TokenKind::Dedent) | None
                    ) {
                        self.tokens.push(Token::new(
                            TokenKind::Newline,
                            Span::new(start, self.pos, line, col),
                        ));
                    }
                    self.at_line_start = true;
                }
                continue;
            }

            if b == b'"' {
                let tok = self.lex_string()?;
                self.tokens.push(tok);
                continue;
            }

            if b.is_ascii_digit() {
                let tok = self.lex_number()?;
                self.tokens.push(tok);
                continue;
            }

            if is_ident_start(b) {
                let tok = self.lex_ident_or_keyword();
                self.tokens.push(tok);
                continue;
            }

            let tok = self.lex_punct()?;
            self.tokens.push(tok);
        }

        if self.paren_depth > 0 {
            return Err(Diagnostic::error(
                "unclosed '(' or '[' before end of file",
                Span::new(self.pos, self.pos, self.line, self.col),
            ));
        }

        if let Some(last) = self.tokens.last() {
            if !matches!(
                last.kind,
                TokenKind::Newline | TokenKind::Indent | TokenKind::Dedent
            ) {
                self.tokens.push(Token::new(
                    TokenKind::Newline,
                    Span::new(self.pos, self.pos, self.line, self.col),
                ));
            }
        }

        while self.indent_stack.len() > 1 {
            self.indent_stack.pop();
            self.tokens.push(Token::new(
                TokenKind::Dedent,
                Span::new(self.pos, self.pos, self.line, self.col),
            ));
        }

        self.tokens.push(Token::new(
            TokenKind::Eof,
            Span::new(self.pos, self.pos, self.line, self.col),
        ));

        Ok(std::mem::take(&mut self.tokens))
    }

    fn handle_indentation(&mut self) -> Result<(), Diagnostic> {
        loop {
            let line_start = self.pos;
            let line = self.line;
            let mut spaces = 0usize;

            while let Some(b) = self.peek() {
                match b {
                    b' ' => {
                        spaces += 1;
                        self.advance();
                    }
                    b'\t' => {
                        return Err(Diagnostic::error(
                            "tabs are not allowed for indentation in Krypt",
                            Span::new(self.pos, self.pos + 1, self.line, self.col),
                        )
                        .with_hint("use 4 spaces per indentation level"));
                    }
                    b'\r' => {
                        self.advance();
                    }
                    _ => break,
                }
            }

            // Skip blank lines and comment-only lines
            match self.peek() {
                None => {
                    self.at_line_start = false;
                    return Ok(());
                }
                Some(b'\n') => {
                    self.advance();
                    continue;
                }
                Some(b'#') => {
                    while let Some(c) = self.peek() {
                        if c == b'\n' {
                            break;
                        }
                        self.advance();
                    }
                    if self.peek() == Some(b'\n') {
                        self.advance();
                    }
                    continue;
                }
                _ => {}
            }

            // Line continuation for indented `.method(...)` chaining
            let current = *self.indent_stack.last().unwrap_or(&0);
            if self.peek() == Some(b'.')
                && self.peek_next() != Some(b'.')
                && spaces >= current
                && matches!(
                    self.tokens.last().map(|t| &t.kind),
                    Some(TokenKind::Newline)
                )
            {
                self.tokens.pop();
                self.at_line_start = false;
                return Ok(());
            }

            self.at_line_start = false;
            let span = Span::new(line_start, self.pos, line, 1);

            if spaces > current {
                self.indent_stack.push(spaces);
                self.tokens.push(Token::new(TokenKind::Indent, span));
            } else if spaces < current {
                while let Some(&top) = self.indent_stack.last() {
                    if top > spaces {
                        self.indent_stack.pop();
                        self.tokens.push(Token::new(TokenKind::Dedent, span));
                    } else {
                        break;
                    }
                }
                if *self.indent_stack.last().unwrap_or(&0) != spaces {
                    return Err(Diagnostic::error(
                        "inconsistent indentation (does not match any outer block)",
                        span,
                    ));
                }
            }

            return Ok(());
        }
    }

    fn lex_string(&mut self) -> Result<Token, Diagnostic> {
        let start = self.pos;
        let line = self.line;
        let col = self.col;
        self.advance(); // opening '"'

        let mut value = String::new();
        loop {
            match self.advance() {
                Some(b'"') => {
                    return Ok(Token::new(
                        TokenKind::Str(value),
                        Span::new(start, self.pos, line, col),
                    ));
                }
                Some(b'\\') => match self.advance() {
                    Some(b'n') => value.push('\n'),
                    Some(b'r') => value.push('\r'),
                    Some(b't') => value.push('\t'),
                    Some(b'\\') => value.push('\\'),
                    Some(b'"') => value.push('"'),
                    Some(b'0') => value.push('\0'),
                    Some(_) => {
                        let escape_start = self.pos - 2;
                        let other = self.src[escape_start + 1..].chars().next().unwrap();
                        return Err(Diagnostic::error(
                            format!("unknown escape sequence '\\{other}'"),
                            Span::new(
                                escape_start,
                                escape_start + 1 + other.len_utf8(),
                                line,
                                col + escape_start - start,
                            ),
                        ));
                    }
                    None => {
                        return Err(Diagnostic::error(
                            "unterminated string literal",
                            Span::new(start, self.pos, line, col),
                        ));
                    }
                },
                Some(b'\n') | None => {
                    return Err(Diagnostic::error(
                        "unterminated string literal",
                        Span::new(start, self.pos, line, col),
                    ));
                }
                Some(b) => {
                    // Handle UTF-8 multi-byte characters safely
                    if b < 0x80 {
                        value.push(b as char);
                    } else {
                        let ch_start = self.pos - 1;
                        let rest = &self.src[ch_start..];
                        let ch = rest.chars().next().ok_or_else(|| {
                            Diagnostic::error(
                                "invalid UTF-8 in string",
                                Span::new(ch_start, self.pos, line, col),
                            )
                        })?;
                        for _ in 1..ch.len_utf8() {
                            self.advance();
                        }
                        value.push(ch);
                    }
                }
            }
        }
    }

    fn lex_number(&mut self) -> Result<Token, Diagnostic> {
        let start = self.pos;
        let line = self.line;
        let col = self.col;

        // Hex or binary integer literal
        if self.peek() == Some(b'0') && matches!(self.peek_next(), Some(b'x' | b'X' | b'b' | b'B'))
        {
            self.advance();
            let prefix = self.advance().unwrap();
            let radix = if prefix == b'x' || prefix == b'X' {
                16
            } else {
                2
            };
            let mut digits = String::new();
            while let Some(b) = self.peek() {
                if b == b'_' {
                    self.advance();
                    continue;
                }
                if (radix == 16 && b.is_ascii_hexdigit())
                    || (radix == 2 && (b == b'0' || b == b'1'))
                {
                    digits.push(b as char);
                    self.advance();
                } else {
                    break;
                }
            }
            if digits.is_empty() {
                return Err(Diagnostic::error(
                    "expected digits after integer base prefix",
                    Span::new(start, self.pos, line, col),
                ));
            }
            let val = i64::from_str_radix(&digits, radix).map_err(|_| {
                Diagnostic::error(
                    "integer literal out of 64-bit signed range",
                    Span::new(start, self.pos, line, col),
                )
            })?;
            return Ok(Token::new(
                TokenKind::Int(val),
                Span::new(start, self.pos, line, col),
            ));
        }

        let mut buf = String::new();
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                buf.push(b as char);
                self.advance();
            } else if b == b'_' {
                self.advance();
            } else {
                break;
            }
        }

        // Only parse as float if '.' is followed by an ASCII digit (so `0..10` stays `0`, `..`, `10`)
        if self.peek() == Some(b'.') && self.peek_next().map_or(false, |c| c.is_ascii_digit()) {
            buf.push('.');
            self.advance();
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    buf.push(b as char);
                    self.advance();
                } else if b == b'_' {
                    self.advance();
                } else {
                    break;
                }
            }
            let val: f64 = buf.parse().map_err(|_| {
                Diagnostic::error(
                    "invalid float literal",
                    Span::new(start, self.pos, line, col),
                )
            })?;
            return Ok(Token::new(
                TokenKind::Float(val),
                Span::new(start, self.pos, line, col),
            ));
        }

        let val: i64 = buf.parse().map_err(|_| {
            Diagnostic::error(
                "integer literal out of 64-bit signed range",
                Span::new(start, self.pos, line, col),
            )
        })?;
        Ok(Token::new(
            TokenKind::Int(val),
            Span::new(start, self.pos, line, col),
        ))
    }

    fn lex_ident_or_keyword(&mut self) -> Token {
        let start = self.pos;
        let line = self.line;
        let col = self.col;

        while let Some(b) = self.peek() {
            if is_ident_continue(b) {
                self.advance();
            } else {
                break;
            }
        }

        let text = &self.src[start..self.pos];
        let kind = match text {
            "def" => TokenKind::Def,
            "fn" => TokenKind::Fn,
            "let" => TokenKind::Let,
            "mut" => TokenKind::Mut,
            "struct" => TokenKind::Struct,
            "enum" => TokenKind::Enum,
            "trait" => TokenKind::Trait,
            "dyn" => TokenKind::Dyn,
            "impl" => TokenKind::Impl,
            "self" => TokenKind::SelfVal,
            "match" => TokenKind::Match,
            "case" => TokenKind::Case,
            "if" => TokenKind::If,
            "elif" => TokenKind::Elif,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "for" => TokenKind::For,
            "in" => TokenKind::In,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "return" => TokenKind::Return,
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "not" => TokenKind::Not,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "as" => TokenKind::As,
            "unsafe" => TokenKind::Unsafe,
            "extern" => TokenKind::Extern,
            "import" => TokenKind::Import,
            "parallel" => TokenKind::Parallel,
            "spawn" => TokenKind::Spawn,
            _ => TokenKind::Ident(text.to_string()),
        };

        Token::new(kind, Span::new(start, self.pos, line, col))
    }

    fn lex_punct(&mut self) -> Result<Token, Diagnostic> {
        let start = self.pos;
        let line = self.line;
        let col = self.col;
        let b = self.advance().unwrap();

        let kind = match b {
            b':' => TokenKind::Colon,
            b',' => TokenKind::Comma,
            b'?' => TokenKind::Question,
            b'@' => TokenKind::At,
            b'(' => {
                self.paren_depth += 1;
                TokenKind::LParen
            }
            b')' => {
                self.paren_depth = self.paren_depth.saturating_sub(1);
                TokenKind::RParen
            }
            b'[' => {
                self.paren_depth += 1;
                TokenKind::LBracket
            }
            b']' => {
                self.paren_depth = self.paren_depth.saturating_sub(1);
                TokenKind::RBracket
            }
            b'%' => TokenKind::Percent,
            b'&' => TokenKind::Amp,
            b'|' => TokenKind::Pipe,
            b'.' => {
                if self.peek() == Some(b'.') {
                    self.advance();
                    if self.peek() == Some(b'=') {
                        self.advance();
                        TokenKind::DotDotEq
                    } else {
                        TokenKind::DotDot
                    }
                } else {
                    TokenKind::Dot
                }
            }
            b'+' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::PlusEq
                } else {
                    TokenKind::Plus
                }
            }
            b'-' => {
                if self.peek() == Some(b'>') {
                    self.advance();
                    TokenKind::Arrow
                } else if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::MinusEq
                } else {
                    TokenKind::Minus
                }
            }
            b'*' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::StarEq
                } else {
                    TokenKind::Star
                }
            }
            b'/' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::SlashEq
                } else {
                    TokenKind::Slash
                }
            }
            b'=' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::EqEq
                } else if self.peek() == Some(b'>') {
                    self.advance();
                    TokenKind::FatArrow
                } else {
                    TokenKind::Eq
                }
            }
            b'!' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::NotEq
                } else {
                    return Err(Diagnostic::error(
                        "unexpected '!' (use 'not' for boolean negation)",
                        Span::new(start, self.pos, line, col),
                    ));
                }
            }
            b'<' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::LtEq
                } else {
                    TokenKind::Lt
                }
            }
            b'>' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::GtEq
                } else {
                    TokenKind::Gt
                }
            }
            _ => {
                let other = self.src[start..].chars().next().unwrap();
                return Err(Diagnostic::error(
                    format!("unexpected character '{other}'"),
                    Span::new(start, start + other.len_utf8(), line, col),
                ));
            }
        };

        Ok(Token::new(kind, Span::new(start, self.pos, line, col)))
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}
