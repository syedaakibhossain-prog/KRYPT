use crate::token::TokenKind;

use super::*;
use crate::span::Diagnostic;

impl<'a> Parser<'a> {
    pub(super) fn parse_expr(&mut self) -> Result<Expr, Diagnostic> {
        if matches!(self.current().kind, TokenKind::Spawn) {
            let start = self.advance().span;
            let inner = self.parse_or()?;
            let span = start.merge(inner.span);
            return Ok(Expr {
                kind: ExprKind::Spawn(Box::new(inner)),
                span: self.node(span),
            });
        }
        self.parse_or()
    }

    pub(super) fn parse_or(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_and()?;
        while matches!(self.current().kind, TokenKind::Or) {
            self.advance();
            let right = self.parse_and()?;
            let span = expr.span.merge(right.span);
            expr = Expr {
                kind: ExprKind::Binary {
                    op: BinaryOp::Or,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span: self.node(span),
            };
        }
        Ok(expr)
    }

    pub(super) fn parse_and(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_cmp()?;
        while matches!(self.current().kind, TokenKind::And) {
            self.advance();
            let right = self.parse_cmp()?;
            let span = expr.span.merge(right.span);
            expr = Expr {
                kind: ExprKind::Binary {
                    op: BinaryOp::And,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span: self.node(span),
            };
        }
        Ok(expr)
    }

    pub(super) fn parse_cmp(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_add()?;
        loop {
            let op = match self.current().kind {
                TokenKind::EqEq => BinaryOp::Eq,
                TokenKind::NotEq => BinaryOp::NotEq,
                TokenKind::Lt => BinaryOp::Lt,
                TokenKind::LtEq => BinaryOp::LtEq,
                TokenKind::Gt => BinaryOp::Gt,
                TokenKind::GtEq => BinaryOp::GtEq,
                _ => break,
            };
            self.advance();
            let right = self.parse_add()?;
            let span = expr.span.merge(right.span);
            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span: self.node(span),
            };
        }
        Ok(expr)
    }

    pub(super) fn parse_add(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_mul()?;
        loop {
            let op = match self.current().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => break,
            };
            self.advance();
            let right = self.parse_mul()?;
            let span = expr.span.merge(right.span);
            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span: self.node(span),
            };
        }
        Ok(expr)
    }

    pub(super) fn parse_mul(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_cast()?;
        loop {
            let op = match self.current().kind {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                TokenKind::Percent => BinaryOp::Rem,
                _ => break,
            };
            self.advance();
            let right = self.parse_cast()?;
            let span = expr.span.merge(right.span);
            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span: self.node(span),
            };
        }
        Ok(expr)
    }

    pub(super) fn parse_cast(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_unary()?;
        while matches!(self.current().kind, TokenKind::As) {
            self.advance();
            let ty = self.parse_type()?;
            let span = expr.span.merge(ty.span);
            expr = Expr {
                kind: ExprKind::Cast {
                    expr: Box::new(expr),
                    ty,
                },
                span: self.node(span),
            };
        }
        Ok(expr)
    }

    pub(super) fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        let tok = self.current().clone();
        match tok.kind {
            TokenKind::Minus => {
                self.advance();
                let inner = self.parse_unary()?;
                let span = tok.span.merge(inner.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(inner),
                    },
                    span: self.node(span),
                })
            }
            TokenKind::Not => {
                self.advance();
                let inner = self.parse_unary()?;
                let span = tok.span.merge(inner.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(inner),
                    },
                    span: self.node(span),
                })
            }
            TokenKind::Amp => {
                self.advance();
                let is_mut = if matches!(self.current().kind, TokenKind::Mut) {
                    self.advance();
                    true
                } else {
                    false
                };
                let inner = self.parse_unary()?;
                let span = tok.span.merge(inner.span);
                Ok(Expr {
                    kind: ExprKind::Borrow {
                        is_mut,
                        expr: Box::new(inner),
                    },
                    span: self.node(span),
                })
            }
            TokenKind::Star => {
                self.advance();
                let inner = self.parse_unary()?;
                let span = tok.span.merge(inner.span);
                Ok(Expr {
                    kind: ExprKind::Deref(Box::new(inner)),
                    span: self.node(span),
                })
            }
            _ => self.parse_postfix(),
        }
    }

    pub(super) fn looks_like_type_app(&self, callee_name: &str) -> bool {
        if callee_name
            .chars()
            .next()
            .map_or(false, |c| c.is_uppercase())
        {
            return true;
        }
        match self.peek_kind(1) {
            TokenKind::Amp | TokenKind::Star | TokenKind::LParen => true,
            TokenKind::Ident(arg) => {
                arg.chars().next().map_or(false, |c| c.is_uppercase())
                    || matches!(
                        arg.as_str(),
                        "i8" | "i16"
                            | "i32"
                            | "i64"
                            | "isize"
                            | "u8"
                            | "u16"
                            | "u32"
                            | "u64"
                            | "usize"
                            | "f32"
                            | "f64"
                            | "bool"
                            | "str"
                    )
            }
            _ => false,
        }
    }

    pub(super) fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.current().kind {
                TokenKind::LBracket => {
                    let is_type_app = match &expr.kind {
                        ExprKind::Var(name) => self.looks_like_type_app(name),
                        _ => false,
                    };
                    if is_type_app {
                        let name = match expr.kind {
                            ExprKind::Var(n) => n,
                            _ => unreachable!(),
                        };
                        let type_args = self.parse_type_arg_list()?;
                        let end = type_args.last().map(|t| t.span).unwrap_or(expr.span);
                        expr = Expr {
                            kind: ExprKind::TypeApp { name, type_args },
                            span: self.node(expr.span.merge(end)),
                        };
                    } else {
                        self.advance(); // '['
                        let index = self.parse_expr()?;
                        let end = self.expect(&TokenKind::RBracket, "']'")?.span;
                        let span = expr.span.merge(end);
                        expr = Expr {
                            kind: ExprKind::Index {
                                target: Box::new(expr),
                                index: Box::new(index),
                            },
                            span: self.node(span),
                        };
                    }
                }
                TokenKind::LParen => {
                    let is_struct_init =
                        matches!(expr.kind, ExprKind::Var(_) | ExprKind::TypeApp { .. })
                            && matches!(self.peek_kind(1), TokenKind::Ident(_))
                            && matches!(self.peek_kind(2), TokenKind::Colon);

                    if is_struct_init {
                        let (name, type_args) = match expr.kind {
                            ExprKind::Var(n) => (n, Vec::new()),
                            ExprKind::TypeApp { name, type_args } => (name, type_args),
                            _ => unreachable!(),
                        };
                        self.advance(); // '('
                        let mut fields = Vec::new();
                        if !matches!(self.current().kind, TokenKind::RParen) {
                            loop {
                                let (fname, _) = self.expect_ident("field name")?;
                                self.expect(&TokenKind::Colon, "':'")?;
                                let fval = self.parse_expr()?;
                                fields.push((fname, fval));
                                if matches!(self.current().kind, TokenKind::Comma) {
                                    self.advance();
                                    if matches!(self.current().kind, TokenKind::RParen) {
                                        break;
                                    }
                                } else {
                                    break;
                                }
                            }
                        }
                        let end = self.expect(&TokenKind::RParen, "')'")?.span;
                        let span = expr.span.merge(end);
                        expr = Expr {
                            kind: ExprKind::StructInit {
                                name,
                                type_args,
                                fields,
                            },
                            span: self.node(span),
                        };
                    } else {
                        self.advance(); // '('
                        let mut args = Vec::new();
                        if !matches!(self.current().kind, TokenKind::RParen) {
                            loop {
                                args.push(self.parse_expr()?);
                                if matches!(self.current().kind, TokenKind::Comma) {
                                    self.advance();
                                    if matches!(self.current().kind, TokenKind::RParen) {
                                        break;
                                    }
                                } else {
                                    break;
                                }
                            }
                        }
                        let end = self.expect(&TokenKind::RParen, "')'")?.span;
                        let span = expr.span.merge(end);
                        expr = Expr {
                            kind: ExprKind::Call {
                                callee: Box::new(expr),
                                args,
                            },
                            span: self.node(span),
                        };
                    }
                }
                TokenKind::Question => {
                    let end = self.advance().span;
                    let span = expr.span.merge(end);
                    expr = Expr {
                        kind: ExprKind::Try(Box::new(expr)),
                        span: self.node(span),
                    };
                }
                TokenKind::Dot => {
                    self.advance();
                    let (member, mspan) = self.expect_ident("field or method name")?;
                    if matches!(self.current().kind, TokenKind::LParen) {
                        self.advance();
                        let mut args = Vec::new();
                        if !matches!(self.current().kind, TokenKind::RParen) {
                            loop {
                                args.push(self.parse_expr()?);
                                if matches!(self.current().kind, TokenKind::Comma) {
                                    self.advance();
                                    if matches!(self.current().kind, TokenKind::RParen) {
                                        break;
                                    }
                                } else {
                                    break;
                                }
                            }
                        }
                        let end = self.expect(&TokenKind::RParen, "')'")?.span;
                        let span = expr.span.merge(end);
                        expr = Expr {
                            kind: ExprKind::MethodCall {
                                receiver: Box::new(expr),
                                method: member,
                                args,
                            },
                            span: self.node(span),
                        };
                    } else {
                        let span = expr.span.merge(mspan);
                        expr = Expr {
                            kind: ExprKind::Field {
                                object: Box::new(expr),
                                field: member,
                            },
                            span: self.node(span),
                        };
                    }
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    pub(super) fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let tok = self.current().clone();
        match tok.kind {
            TokenKind::Int(v) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Int(v),
                    span: self.node(tok.span),
                })
            }
            TokenKind::Float(v) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Float(v),
                    span: self.node(tok.span),
                })
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Bool(true),
                    span: self.node(tok.span),
                })
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Bool(false),
                    span: self.node(tok.span),
                })
            }
            TokenKind::Str(s) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Str(s),
                    span: self.node(tok.span),
                })
            }
            TokenKind::SelfVal => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::SelfVal,
                    span: self.node(tok.span),
                })
            }
            TokenKind::Ident(name) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Var(name),
                    span: self.node(tok.span),
                })
            }
            TokenKind::LBracket => {
                self.advance();
                let mut elements = Vec::new();
                if !matches!(self.current().kind, TokenKind::RBracket) {
                    loop {
                        elements.push(self.parse_expr()?);
                        if matches!(self.current().kind, TokenKind::Comma) {
                            self.advance();
                            if matches!(self.current().kind, TokenKind::RBracket) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                let end = self.expect(&TokenKind::RBracket, "']'")?.span;
                Ok(Expr {
                    kind: ExprKind::VecLit(elements),
                    span: self.node(tok.span.merge(end)),
                })
            }
            TokenKind::Pipe => {
                self.advance();
                let mut params = Vec::new();
                if !matches!(self.current().kind, TokenKind::Pipe) {
                    loop {
                        let (pname, _) = self.expect_ident("closure parameter name")?;
                        let pty = if matches!(self.current().kind, TokenKind::Colon) {
                            self.advance();
                            Some(self.parse_type()?)
                        } else {
                            None
                        };
                        params.push((pname, pty));
                        if matches!(self.current().kind, TokenKind::Comma) {
                            self.advance();
                            if matches!(self.current().kind, TokenKind::Pipe) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::Pipe, "'|'")?;
                let ret = if matches!(self.current().kind, TokenKind::Arrow) {
                    self.advance();
                    let r = self.parse_type()?;
                    if matches!(self.current().kind, TokenKind::Colon) {
                        self.advance();
                    }
                    Some(r)
                } else {
                    None
                };
                let body = self.parse_expr()?;
                let end = body.span;
                Ok(Expr {
                    kind: ExprKind::Closure {
                        params,
                        ret,
                        body: Box::new(body),
                    },
                    span: self.node(tok.span.merge(end)),
                })
            }
            TokenKind::LParen => {
                self.advance();
                if matches!(self.current().kind, TokenKind::RParen) {
                    let end = self.advance().span;
                    return Ok(Expr {
                        kind: ExprKind::Unit,
                        span: self.node(tok.span.merge(end)),
                    });
                }
                let inner = self.parse_expr()?;
                self.expect(&TokenKind::RParen, "')'")?;
                Ok(inner)
            }
            _ => Err(Diagnostic::error(
                format!("expected expression, found {:?}", tok.kind),
                tok.span,
            )),
        }
    }
}
