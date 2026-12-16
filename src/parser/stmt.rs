use crate::token::TokenKind;

use super::*;
use crate::span::Diagnostic;

impl<'a> Parser<'a> {
    pub(super) fn parse_block(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        self.expect(&TokenKind::Newline, "newline before block")?;
        self.expect(&TokenKind::Indent, "indented block")?;
        let mut stmts = Vec::new();
        while !matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
            self.skip_newlines();
            if matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
                break;
            }
            stmts.push(self.parse_stmt()?);
        }
        self.expect(&TokenKind::Dedent, "dedent after block")?;
        Ok(stmts)
    }

    pub(super) fn parse_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let tok = self.current().clone();
        match tok.kind {
            TokenKind::Let => self.parse_let(),
            TokenKind::Return => self.parse_return(),
            TokenKind::Break => {
                self.advance();
                self.expect(&TokenKind::Newline, "newline after 'break'")?;
                Ok(Stmt {
                    kind: StmtKind::Break,
                    span: self.node(tok.span),
                })
            }
            TokenKind::Continue => {
                self.advance();
                self.expect(&TokenKind::Newline, "newline after 'continue'")?;
                Ok(Stmt {
                    kind: StmtKind::Continue,
                    span: self.node(tok.span),
                })
            }
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::For => self.parse_for(),
            TokenKind::Match => self.parse_match(),
            TokenKind::Unsafe => self.parse_unsafe(),
            TokenKind::Parallel => self.parse_parallel(),
            _ => self.parse_assign_or_expr_stmt(),
        }
    }

    pub(super) fn parse_unsafe(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Unsafe, "'unsafe'")?.span;
        self.expect(&TokenKind::Colon, "':'")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);
        Ok(Stmt {
            kind: StmtKind::Unsafe { body },
            span: self.node(start.merge(end)),
        })
    }

    pub(super) fn parse_parallel(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Parallel, "'parallel'")?.span;
        self.expect(&TokenKind::Colon, "':'")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);
        Ok(Stmt {
            kind: StmtKind::Parallel { body },
            span: self.node(start.merge(end)),
        })
    }

    pub(super) fn parse_let(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Let, "'let'")?.span;
        let is_mut = if matches!(self.current().kind, TokenKind::Mut) {
            self.advance();
            true
        } else {
            false
        };
        let (name, _) = self.expect_ident("variable name")?;
        let ty = if matches!(self.current().kind, TokenKind::Colon) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(&TokenKind::Eq, "'='")?;
        let value = self.parse_expr()?;
        let end = value.span;
        self.expect(&TokenKind::Newline, "newline after let statement")?;
        Ok(Stmt {
            kind: StmtKind::Let {
                name,
                is_mut,
                ty,
                value,
            },
            span: self.node(start.merge(end)),
        })
    }

    pub(super) fn parse_return(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Return, "'return'")?.span;
        if matches!(self.current().kind, TokenKind::Newline) {
            self.advance();
            return Ok(Stmt {
                kind: StmtKind::Return(None),
                span: self.node(start),
            });
        }
        let expr = self.parse_expr()?;
        let end = expr.span;
        self.expect(&TokenKind::Newline, "newline after return")?;
        Ok(Stmt {
            kind: StmtKind::Return(Some(expr)),
            span: self.node(start.merge(end)),
        })
    }

    pub(super) fn parse_if(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::If, "'if'")?.span;
        let cond = self.parse_expr()?;
        self.expect(&TokenKind::Colon, "':'")?;
        let body = self.parse_block()?;
        let mut end = body.last().map_or(start, |stmt| stmt.span);
        let mut branches = vec![(cond, body)];

        while matches!(self.current().kind, TokenKind::Elif) {
            self.advance();
            let c = self.parse_expr()?;
            self.expect(&TokenKind::Colon, "':'")?;
            let b = self.parse_block()?;
            if let Some(last) = b.last() {
                end = last.span;
            }
            branches.push((c, b));
        }

        let else_body = if matches!(self.current().kind, TokenKind::Else) {
            self.advance();
            self.expect(&TokenKind::Colon, "':'")?;
            let b = self.parse_block()?;
            if let Some(last) = b.last() {
                end = last.span;
            }
            Some(b)
        } else {
            None
        };

        Ok(Stmt {
            kind: StmtKind::If {
                branches,
                else_body,
            },
            span: self.node(start.merge(end)),
        })
    }

    pub(super) fn parse_while(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::While, "'while'")?.span;
        let cond = self.parse_expr()?;
        self.expect(&TokenKind::Colon, "':'")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);
        Ok(Stmt {
            kind: StmtKind::While { cond, body },
            span: self.node(start.merge(end)),
        })
    }

    pub(super) fn parse_for(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::For, "'for'")?.span;
        let (var, _) = self.expect_ident("loop variable")?;
        self.expect(&TokenKind::In, "'in'")?;
        let first = self.parse_expr()?;
        let iter = match self.current().kind {
            TokenKind::DotDot => {
                self.advance();
                let range_end = self.parse_expr()?;
                ForIter::Range {
                    start: first,
                    end: range_end,
                    inclusive: false,
                }
            }
            TokenKind::DotDotEq => {
                self.advance();
                let range_end = self.parse_expr()?;
                ForIter::Range {
                    start: first,
                    end: range_end,
                    inclusive: true,
                }
            }
            _ => ForIter::Expr(first),
        };
        self.expect(&TokenKind::Colon, "':'")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);
        Ok(Stmt {
            kind: StmtKind::For { var, iter, body },
            span: self.node(start.merge(end)),
        })
    }

    pub(super) fn parse_match(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Match, "'match'")?.span;
        let scrutinee = self.parse_expr()?;
        self.expect(&TokenKind::Colon, "':'")?;
        self.expect(&TokenKind::Newline, "newline after match")?;
        self.expect(&TokenKind::Indent, "indented match arms")?;

        let mut arms = Vec::new();
        while !matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
            self.skip_newlines();
            if matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
                break;
            }
            let arm_start = self.expect(&TokenKind::Case, "'case'")?.span;
            let pattern = self.parse_pattern()?;
            self.expect(&TokenKind::Colon, "':'")?;
            let body = self.parse_block()?;
            let arm_end = body.last().map(|s| s.span).unwrap_or(arm_start);
            arms.push(MatchArm {
                pattern,
                body,
                span: self.node(arm_start.merge(arm_end)),
            });
        }

        let end = self.expect(&TokenKind::Dedent, "dedent after match")?.span;
        Ok(Stmt {
            kind: StmtKind::Match { scrutinee, arms },
            span: self.node(start.merge(end)),
        })
    }

    pub(super) fn parse_pattern(&mut self) -> Result<Pattern, Diagnostic> {
        let tok = self.current().clone();
        match tok.kind {
            TokenKind::Int(v) => {
                self.advance();
                Ok(Pattern::Int(v))
            }
            TokenKind::Minus => {
                self.advance();
                if let TokenKind::Int(v) = self.current().kind {
                    self.advance();
                    let neg = v.checked_neg().ok_or_else(|| {
                        Diagnostic::error("integer literal out of 64-bit signed range", tok.span)
                    })?;
                    Ok(Pattern::Int(neg))
                } else {
                    Err(Diagnostic::error(
                        "expected integer after '-' in pattern",
                        tok.span,
                    ))
                }
            }
            TokenKind::True => {
                self.advance();
                Ok(Pattern::Bool(true))
            }
            TokenKind::False => {
                self.advance();
                Ok(Pattern::Bool(false))
            }
            TokenKind::Str(s) => {
                self.advance();
                Ok(Pattern::Str(s))
            }
            TokenKind::Ident(name) => {
                self.advance();
                if name == "_" {
                    return Ok(Pattern::Wildcard);
                }
                if matches!(self.current().kind, TokenKind::LParen) {
                    self.advance();
                    let mut bindings = Vec::new();
                    if !matches!(self.current().kind, TokenKind::RParen) {
                        loop {
                            let (b, _) = self.expect_ident("binding name")?;
                            bindings.push(b);
                            if matches!(self.current().kind, TokenKind::Comma) {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(&TokenKind::RParen, "')'")?;
                    Ok(Pattern::Variant { name, bindings })
                } else {
                    Ok(Pattern::Ident(name))
                }
            }
            _ => Err(Diagnostic::error(
                format!("expected match pattern, found {:?}", tok.kind),
                tok.span,
            )),
        }
    }

    pub(super) fn parse_assign_or_expr_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let lhs = self.parse_expr()?;
        let op = match self.current().kind {
            TokenKind::Eq => Some(AssignOp::Assign),
            TokenKind::PlusEq => Some(AssignOp::AddAssign),
            TokenKind::MinusEq => Some(AssignOp::SubAssign),
            TokenKind::StarEq => Some(AssignOp::MulAssign),
            TokenKind::SlashEq => Some(AssignOp::DivAssign),
            _ => None,
        };

        if let Some(op) = op {
            self.advance();
            let rhs = self.parse_expr()?;
            let span = lhs.span.merge(rhs.span);
            let target = match lhs.kind {
                ExprKind::Var(name) => AssignTarget::Var(name),
                ExprKind::Deref(inner) => match inner.kind {
                    ExprKind::Var(name) => AssignTarget::Deref(name),
                    _ => {
                        return Err(Diagnostic::error(
                            "dereference assignment target must be '*var'",
                            lhs.span,
                        ));
                    }
                },
                ExprKind::Field { object, field } => AssignTarget::Field {
                    object: *object,
                    field,
                },
                ExprKind::Index { target, index } => AssignTarget::Index {
                    target: *target,
                    index: *index,
                },
                _ => {
                    return Err(Diagnostic::error("invalid assignment target", lhs.span));
                }
            };
            self.expect(&TokenKind::Newline, "newline after assignment")?;
            Ok(Stmt {
                kind: StmtKind::Assign {
                    target,
                    op,
                    value: rhs,
                },
                span: self.node(span),
            })
        } else {
            let span = lhs.span;
            self.expect(&TokenKind::Newline, "newline after expression")?;
            Ok(Stmt {
                kind: StmtKind::Expr(lhs),
                span: self.node(span),
            })
        }
    }
}
