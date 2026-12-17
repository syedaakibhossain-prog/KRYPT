use crate::ast::*;
use crate::span::{Diagnostic, Span};
use crate::token::{Token, TokenKind};

mod expr;
mod items;
mod stmt;

pub fn parse(tokens: &[Token]) -> Result<Module, Diagnostic> {
    let mut parser = Parser {
        tokens,
        pos: 0,
        ordinal: 0,
    };
    parser.parse_module()
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    ordinal: u32,
}

impl<'a> Parser<'a> {
    fn node(&mut self, mut span: Span) -> Span {
        self.ordinal += 1;
        span.id.ordinal = self.ordinal;
        span
    }

    fn current(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("tokens must include Eof"))
    }

    fn peek_kind(&self, offset: usize) -> &TokenKind {
        self.tokens
            .get(self.pos + offset)
            .map(|t| &t.kind)
            .unwrap_or(&TokenKind::Eof)
    }

    fn advance(&mut self) -> Token {
        let tok = self.current().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn skip_newlines(&mut self) {
        while matches!(self.current().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn expect(&mut self, expected: &TokenKind, what: &str) -> Result<Token, Diagnostic> {
        if &self.current().kind == expected {
            Ok(self.advance())
        } else {
            Err(Diagnostic::error(
                format!("expected {}, found {:?}", what, self.current().kind),
                self.current().span,
            )
            .with_code("K0101"))
        }
    }

    fn expect_ident(&mut self, what: &str) -> Result<(String, Span), Diagnostic> {
        let tok = self.current().clone();
        match tok.kind {
            TokenKind::Ident(name) => {
                self.advance();
                Ok((name, tok.span))
            }
            _ => Err(Diagnostic::error(
                format!("expected {}, found {:?}", what, tok.kind),
                tok.span,
            )
            .with_code("K0101")),
        }
    }
}
