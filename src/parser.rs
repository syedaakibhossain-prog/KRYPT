use crate::ast::*;
use crate::span::{Diagnostic, Span};
use crate::token::{Token, TokenKind};

pub fn parse(tokens: &[Token]) -> Result<Module, Diagnostic> {
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_module()
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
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
            ))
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
            )),
        }
    }

    fn parse_module(&mut self) -> Result<Module, Diagnostic> {
        let mut items = Vec::new();
        self.skip_newlines();
        while !matches!(self.current().kind, TokenKind::Eof) {
            let item = match self.current().kind {
                TokenKind::Import => Item::Import(self.parse_import()?),
                TokenKind::At => {
                    self.advance();
                    let (attr, aspan) = self.expect_ident("decorator name")?;
                    if attr != "test" {
                        return Err(Diagnostic::error(
                            format!("unknown decorator '@{}'; only '@test' is supported", attr),
                            aspan,
                        ));
                    }
                    self.expect(&TokenKind::Newline, "newline after '@test'")?;
                    self.skip_newlines();
                    let mut f = if matches!(self.current().kind, TokenKind::Unsafe)
                        && matches!(self.peek_kind(1), TokenKind::Def)
                    {
                        self.advance();
                        self.parse_fn(true, false)?
                    } else if matches!(self.current().kind, TokenKind::Def) {
                        self.parse_fn(false, false)?
                    } else {
                        return Err(Diagnostic::error(
                            "expected 'def' after '@test'",
                            self.current().span,
                        ));
                    };
                    f.is_test = true;
                    Item::Fn(f)
                }
                TokenKind::Def => Item::Fn(self.parse_fn(false, false)?),
                TokenKind::Unsafe => {
                    if matches!(self.peek_kind(1), TokenKind::Def) {
                        self.advance();
                        Item::Fn(self.parse_fn(true, false)?)
                    } else {
                        return Err(Diagnostic::error(
                            "expected 'def' after top-level 'unsafe'",
                            self.current().span,
                        ));
                    }
                }
                TokenKind::Struct => Item::Struct(self.parse_struct()?),
                TokenKind::Enum => Item::Enum(self.parse_enum()?),
                TokenKind::Trait => Item::Trait(self.parse_trait()?),
                TokenKind::Impl => Item::Impl(self.parse_impl()?),
                TokenKind::Extern => Item::ExternBlock(self.parse_extern_block()?),
                _ => {
                    return Err(Diagnostic::error(
                        format!(
                            "expected top-level declaration ('import', 'def', 'struct', 'enum', 'trait', 'impl', 'extern'), found {:?}",
                            self.current().kind
                        ),
                        self.current().span,
                    ));
                }
            };
            items.push(item);
            self.skip_newlines();
        }
        Ok(Module { items })
    }

    fn parse_import(&mut self) -> Result<ImportDef, Diagnostic> {
        let start = self.expect(&TokenKind::Import, "'import'")?.span;
        let mut path = Vec::new();
        let (first, mut end) = self.expect_ident("module name")?;
        path.push(first);
        while matches!(self.current().kind, TokenKind::Dot) {
            self.advance();
            let (seg, seg_span) = self.expect_ident("submodule name")?;
            end = seg_span;
            path.push(seg);
        }
        self.expect(&TokenKind::Newline, "newline after import")?;
        Ok(ImportDef {
            path,
            span: start.merge(end),
        })
    }

    fn parse_generic_params(&mut self) -> Result<Vec<GenericParam>, Diagnostic> {
        if !matches!(self.current().kind, TokenKind::LBracket) {
            return Ok(Vec::new());
        }
        self.advance();
        let mut params = Vec::new();
        if !matches!(self.current().kind, TokenKind::RBracket) {
            loop {
                let (name, mut span) = self.expect_ident("generic parameter name")?;
                let mut bounds = Vec::new();
                if matches!(self.current().kind, TokenKind::Colon) {
                    self.advance();
                    loop {
                        let (bname, bspan) = self.expect_ident("trait bound")?;
                        span = span.merge(bspan);
                        bounds.push(bname);
                        if matches!(self.current().kind, TokenKind::Plus) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                params.push(GenericParam { name, bounds, span });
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
        self.expect(&TokenKind::RBracket, "']'")?;
        Ok(params)
    }

    fn parse_struct(&mut self) -> Result<StructDef, Diagnostic> {
        let start = self.expect(&TokenKind::Struct, "'struct'")?.span;
        let (name, _) = self.expect_ident("struct name")?;
        let generics = self.parse_generic_params()?;
        self.expect(&TokenKind::Colon, "':'")?;
        self.expect(&TokenKind::Newline, "newline after ':'")?;
        self.expect(&TokenKind::Indent, "indented struct body")?;

        let mut fields = Vec::new();
        while !matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
            self.skip_newlines();
            if matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
                break;
            }
            let (fname, fspan) = self.expect_ident("field name")?;
            self.expect(&TokenKind::Colon, "':'")?;
            let ty = self.parse_type()?;
            let end_span = ty.span;
            self.expect(&TokenKind::Newline, "newline after struct field")?;
            fields.push(FieldDef {
                name: fname,
                ty,
                span: fspan.merge(end_span),
            });
        }

        let end = self.expect(&TokenKind::Dedent, "dedent after struct body")?.span;
        Ok(StructDef {
            name,
            generics,
            fields,
            span: start.merge(end),
            module_ns: None,
        })
    }

    fn parse_enum(&mut self) -> Result<EnumDef, Diagnostic> {
        let start = self.expect(&TokenKind::Enum, "'enum'")?.span;
        let (name, _) = self.expect_ident("enum name")?;
        let generics = self.parse_generic_params()?;
        self.expect(&TokenKind::Colon, "':'")?;
        self.expect(&TokenKind::Newline, "newline after ':'")?;
        self.expect(&TokenKind::Indent, "indented enum body")?;

        let mut variants = Vec::new();
        while !matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
            self.skip_newlines();
            if matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
                break;
            }
            let (vname, vspan) = self.expect_ident("variant name")?;
            let mut fields = Vec::new();
            let mut end_span = vspan;
            if matches!(self.current().kind, TokenKind::LParen) {
                self.advance();
                if !matches!(self.current().kind, TokenKind::RParen) {
                    loop {
                        fields.push(self.parse_type()?);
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
                end_span = self.expect(&TokenKind::RParen, "')'")?.span;
            }
            self.expect(&TokenKind::Newline, "newline after enum variant")?;
            variants.push(VariantDef {
                name: vname,
                fields,
                span: vspan.merge(end_span),
            });
        }

        let end = self.expect(&TokenKind::Dedent, "dedent after enum body")?.span;
        Ok(EnumDef {
            name,
            generics,
            variants,
            span: start.merge(end),
            module_ns: None,
        })
    }

    fn parse_trait(&mut self) -> Result<TraitDef, Diagnostic> {
        let start = self.expect(&TokenKind::Trait, "'trait'")?.span;
        let (name, _) = self.expect_ident("trait name")?;
        self.expect(&TokenKind::Colon, "':'")?;
        self.expect(&TokenKind::Newline, "newline after trait header")?;
        self.expect(&TokenKind::Indent, "indented trait body")?;

        let mut methods = Vec::new();
        while !matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
            self.skip_newlines();
            if matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
                break;
            }
            let mstart = self.expect(&TokenKind::Def, "'def'")?.span;
            let (mname, _) = self.expect_ident("method name")?;
            let (receiver, params) = self.parse_fn_params(true)?;
            let return_type = if matches!(self.current().kind, TokenKind::Arrow) {
                self.advance();
                Some(self.parse_type()?)
            } else {
                None
            };
            let mend = return_type.as_ref().map(|t| t.span).unwrap_or(mstart);
            self.expect(&TokenKind::Newline, "newline after trait method signature")?;
            methods.push(TraitMethodSig {
                name: mname,
                receiver,
                params,
                return_type,
                span: mstart.merge(mend),
            });
        }

        let end = self.expect(&TokenKind::Dedent, "dedent after trait body")?.span;
        Ok(TraitDef {
            name,
            methods,
            span: start.merge(end),
        })
    }

    fn parse_impl(&mut self) -> Result<ImplDef, Diagnostic> {
        let start = self.expect(&TokenKind::Impl, "'impl'")?.span;
        let generics = self.parse_generic_params()?;
        let (first_name, _) = self.expect_ident("type or trait name")?;
        let first_args = if matches!(self.current().kind, TokenKind::LBracket) {
            self.parse_type_arg_list()?
        } else {
            Vec::new()
        };

        let (trait_name, target_name, target_args) = if matches!(self.current().kind, TokenKind::For)
        {
            if !first_args.is_empty() {
                return Err(Diagnostic::error(
                    "traits do not take generic arguments in v0.2",
                    self.current().span,
                ));
            }
            self.advance();
            let (tname, _) = self.expect_ident("implementing type name")?;
            let targs = if matches!(self.current().kind, TokenKind::LBracket) {
                self.parse_type_arg_list()?
            } else {
                Vec::new()
            };
            (Some(first_name), tname, targs)
        } else {
            (None, first_name, first_args)
        };

        self.expect(&TokenKind::Colon, "':'")?;
        self.expect(&TokenKind::Newline, "newline after impl header")?;
        self.expect(&TokenKind::Indent, "indented impl body")?;

        let mut methods = Vec::new();
        while !matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
            self.skip_newlines();
            if matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
                break;
            }
            let is_unsafe = if matches!(self.current().kind, TokenKind::Unsafe) {
                self.advance();
                true
            } else {
                false
            };
            methods.push(self.parse_fn(is_unsafe, true)?);
        }

        let end = self.expect(&TokenKind::Dedent, "dedent after impl body")?.span;
        Ok(ImplDef {
            generics,
            trait_name,
            target_name,
            target_args,
            methods,
            span: start.merge(end),
        })
    }

    fn parse_extern_block(&mut self) -> Result<ExternBlock, Diagnostic> {
        let start = self.expect(&TokenKind::Extern, "'extern'")?.span;
        let abi = match self.current().kind.clone() {
            TokenKind::Str(s) => {
                self.advance();
                s
            }
            _ => {
                return Err(Diagnostic::error(
                    "expected ABI string literal (e.g. \"C\") after 'extern'",
                    self.current().span,
                ));
            }
        };
        if abi != "C" {
            return Err(Diagnostic::error(
                format!("unsupported extern ABI \"{}\"; only \"C\" is supported", abi),
                self.current().span,
            ));
        }
        self.expect(&TokenKind::Colon, "':'")?;
        self.expect(&TokenKind::Newline, "newline after extern header")?;
        self.expect(&TokenKind::Indent, "indented extern block")?;

        let mut decls = Vec::new();
        while !matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
            self.skip_newlines();
            if matches!(self.current().kind, TokenKind::Dedent | TokenKind::Eof) {
                break;
            }
            let dstart = self.expect(&TokenKind::Def, "'def'")?.span;
            let (name, _) = self.expect_ident("extern function name")?;
            let (_, params) = self.parse_fn_params(false)?;
            let return_type = if matches!(self.current().kind, TokenKind::Arrow) {
                self.advance();
                Some(self.parse_type()?)
            } else {
                None
            };
            let dend = return_type.as_ref().map(|t| t.span).unwrap_or(dstart);
            self.expect(&TokenKind::Newline, "newline after extern declaration")?;
            decls.push(ExternFnDecl {
                name,
                params,
                return_type,
                span: dstart.merge(dend),
            });
        }

        let end = self.expect(&TokenKind::Dedent, "dedent after extern block")?.span;
        Ok(ExternBlock {
            abi,
            decls,
            span: start.merge(end),
        })
    }

    fn parse_fn(&mut self, is_unsafe: bool, allow_self: bool) -> Result<FnDef, Diagnostic> {
        let start = self.expect(&TokenKind::Def, "'def'")?.span;
        let (name, _) = self.expect_ident("function name")?;
        let generics = self.parse_generic_params()?;
        let (receiver, params) = self.parse_fn_params(allow_self)?;

        let return_type = if matches!(self.current().kind, TokenKind::Arrow) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };

        self.expect(&TokenKind::Colon, "':'")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);

        Ok(FnDef {
            name,
            generics,
            is_unsafe,
            is_test: false,
            receiver,
            params,
            return_type,
            body,
            span: start.merge(end),
            module_ns: None,
        })
    }

    fn parse_fn_params(
        &mut self,
        allow_self: bool,
    ) -> Result<(Option<ReceiverKind>, Vec<Param>), Diagnostic> {
        self.expect(&TokenKind::LParen, "'('")?;
        let mut receiver = None;
        let mut params = Vec::new();
        let mut first = true;

        if !matches!(self.current().kind, TokenKind::RParen) {
            loop {
                if first && allow_self {
                    first = false;
                    if matches!(self.current().kind, TokenKind::SelfVal) {
                        self.advance();
                        receiver = Some(ReceiverKind::Value { is_mut: false });
                        if matches!(self.current().kind, TokenKind::Comma) {
                            self.advance();
                            if matches!(self.current().kind, TokenKind::RParen) {
                                break;
                            }
                            continue;
                        } else {
                            break;
                        }
                    } else if matches!(self.current().kind, TokenKind::Mut)
                        && matches!(self.peek_kind(1), TokenKind::SelfVal)
                    {
                        self.advance();
                        self.advance();
                        receiver = Some(ReceiverKind::Value { is_mut: true });
                        if matches!(self.current().kind, TokenKind::Comma) {
                            self.advance();
                            if matches!(self.current().kind, TokenKind::RParen) {
                                break;
                            }
                            continue;
                        } else {
                            break;
                        }
                    } else if matches!(self.current().kind, TokenKind::Amp) {
                        if matches!(self.peek_kind(1), TokenKind::SelfVal) {
                            self.advance();
                            self.advance();
                            receiver = Some(ReceiverKind::Ref { is_mut: false });
                            if matches!(self.current().kind, TokenKind::Comma) {
                                self.advance();
                                if matches!(self.current().kind, TokenKind::RParen) {
                                    break;
                                }
                                continue;
                            } else {
                                break;
                            }
                        } else if matches!(self.peek_kind(1), TokenKind::Mut)
                            && matches!(self.peek_kind(2), TokenKind::SelfVal)
                        {
                            self.advance();
                            self.advance();
                            self.advance();
                            receiver = Some(ReceiverKind::Ref { is_mut: true });
                            if matches!(self.current().kind, TokenKind::Comma) {
                                self.advance();
                                if matches!(self.current().kind, TokenKind::RParen) {
                                    break;
                                }
                                continue;
                            } else {
                                break;
                            }
                        }
                    }
                }
                first = false;

                let pstart = self.current().span;
                let is_mut = if matches!(self.current().kind, TokenKind::Mut) {
                    self.advance();
                    true
                } else {
                    false
                };
                let (pname, _) = self.expect_ident("parameter name")?;
                self.expect(&TokenKind::Colon, "':'")?;
                let ty = self.parse_type()?;
                let pspan = pstart.merge(ty.span);
                params.push(Param {
                    name: pname,
                    is_mut,
                    ty,
                    span: pspan,
                });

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
        self.expect(&TokenKind::RParen, "')'")?;
        Ok((receiver, params))
    }

    fn parse_type_arg_list(&mut self) -> Result<Vec<TypeExpr>, Diagnostic> {
        self.expect(&TokenKind::LBracket, "'['")?;
        let mut args = Vec::new();
        if !matches!(self.current().kind, TokenKind::RBracket) {
            loop {
                args.push(self.parse_type()?);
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
        self.expect(&TokenKind::RBracket, "']'")?;
        Ok(args)
    }

    fn parse_type(&mut self) -> Result<TypeExpr, Diagnostic> {
        let tok = self.current().clone();
        match tok.kind {
            TokenKind::LParen => {
                self.advance();
                let end = self.expect(&TokenKind::RParen, "')' for unit type '()'")?.span;
                Ok(TypeExpr {
                    kind: TypeExprKind::Unit,
                    span: tok.span.merge(end),
                })
            }
            TokenKind::Fn => {
                self.advance();
                self.expect(&TokenKind::LParen, "'(' after 'fn'")?;
                let mut params = Vec::new();
                if !matches!(self.current().kind, TokenKind::RParen) {
                    loop {
                        params.push(self.parse_type()?);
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
                let rparen = self.expect(&TokenKind::RParen, "')'")?.span;
                let (ret, end) = if matches!(self.current().kind, TokenKind::Arrow) {
                    self.advance();
                    let r = self.parse_type()?;
                    let s = r.span;
                    (r, s)
                } else {
                    (
                        TypeExpr {
                            kind: TypeExprKind::Unit,
                            span: rparen,
                        },
                        rparen,
                    )
                };
                Ok(TypeExpr {
                    kind: TypeExprKind::Fn {
                        params,
                        ret: Box::new(ret),
                    },
                    span: tok.span.merge(end),
                })
            }
            TokenKind::Amp => {
                self.advance();
                if matches!(self.current().kind, TokenKind::LBracket) {
                    self.advance();
                    let elem = self.parse_type()?;
                    let end = self.expect(&TokenKind::RBracket, "']'")?.span;
                    return Ok(TypeExpr {
                        kind: TypeExprKind::Slice(Box::new(elem)),
                        span: tok.span.merge(end),
                    });
                }
                let is_mut = if matches!(self.current().kind, TokenKind::Mut) {
                    self.advance();
                    true
                } else {
                    false
                };
                let inner = self.parse_type()?;
                let span = tok.span.merge(inner.span);
                Ok(TypeExpr {
                    kind: TypeExprKind::Ref {
                        is_mut,
                        inner: Box::new(inner),
                    },
                    span,
                })
            }
            TokenKind::Star => {
                self.advance();
                let is_mut = if matches!(self.current().kind, TokenKind::Mut) {
                    self.advance();
                    true
                } else {
                    false
                };
                let inner = self.parse_type()?;
                let span = tok.span.merge(inner.span);
                Ok(TypeExpr {
                    kind: TypeExprKind::Ptr {
                        is_mut,
                        inner: Box::new(inner),
                    },
                    span,
                })
            }
            TokenKind::Ident(name) => {
                self.advance();
                let mut args = Vec::new();
                let mut end = tok.span;
                if matches!(self.current().kind, TokenKind::LBracket) {
                    args = self.parse_type_arg_list()?;
                    if let Some(last) = args.last() {
                        end = last.span;
                    }
                }
                Ok(TypeExpr {
                    kind: TypeExprKind::Named(name, args),
                    span: tok.span.merge(end),
                })
            }
            TokenKind::Dyn => {
                self.advance();
                let (tname, tspan) = self.expect_ident("trait name after 'dyn'")?;
                Ok(TypeExpr {
                    kind: TypeExprKind::DynTrait(tname),
                    span: tok.span.merge(tspan),
                })
            }
            _ => Err(Diagnostic::error(
                format!("expected type, found {:?}", tok.kind),
                tok.span,
            )),
        }
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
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

    fn parse_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let tok = self.current().clone();
        match tok.kind {
            TokenKind::Let => self.parse_let(),
            TokenKind::Return => self.parse_return(),
            TokenKind::Break => {
                self.advance();
                self.expect(&TokenKind::Newline, "newline after 'break'")?;
                Ok(Stmt {
                    kind: StmtKind::Break,
                    span: tok.span,
                })
            }
            TokenKind::Continue => {
                self.advance();
                self.expect(&TokenKind::Newline, "newline after 'continue'")?;
                Ok(Stmt {
                    kind: StmtKind::Continue,
                    span: tok.span,
                })
            }
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::For => self.parse_for(),
            TokenKind::Match => self.parse_match(),
            TokenKind::Unsafe => self.parse_unsafe(),
            _ => self.parse_assign_or_expr_stmt(),
        }
    }

    fn parse_unsafe(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Unsafe, "'unsafe'")?.span;
        self.expect(&TokenKind::Colon, "':'")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);
        Ok(Stmt {
            kind: StmtKind::Unsafe { body },
            span: start.merge(end),
        })
    }

    fn parse_let(&mut self) -> Result<Stmt, Diagnostic> {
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
            span: start.merge(end),
        })
    }

    fn parse_return(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Return, "'return'")?.span;
        if matches!(self.current().kind, TokenKind::Newline) {
            self.advance();
            return Ok(Stmt {
                kind: StmtKind::Return(None),
                span: start,
            });
        }
        let expr = self.parse_expr()?;
        let end = expr.span;
        self.expect(&TokenKind::Newline, "newline after return")?;
        Ok(Stmt {
            kind: StmtKind::Return(Some(expr)),
            span: start.merge(end),
        })
    }

    fn parse_if(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::If, "'if'")?.span;
        let cond = self.parse_expr()?;
        self.expect(&TokenKind::Colon, "':'")?;
        let body = self.parse_block()?;
        let mut branches = vec![(cond, body)];
        let mut end = start;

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
            span: start.merge(end),
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::While, "'while'")?.span;
        let cond = self.parse_expr()?;
        self.expect(&TokenKind::Colon, "':'")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);
        Ok(Stmt {
            kind: StmtKind::While { cond, body },
            span: start.merge(end),
        })
    }

    fn parse_for(&mut self) -> Result<Stmt, Diagnostic> {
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
            span: start.merge(end),
        })
    }

    fn parse_match(&mut self) -> Result<Stmt, Diagnostic> {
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
                span: arm_start.merge(arm_end),
            });
        }

        let end = self.expect(&TokenKind::Dedent, "dedent after match")?.span;
        Ok(Stmt {
            kind: StmtKind::Match { scrutinee, arms },
            span: start.merge(end),
        })
    }

    fn parse_pattern(&mut self) -> Result<Pattern, Diagnostic> {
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

    fn parse_assign_or_expr_stmt(&mut self) -> Result<Stmt, Diagnostic> {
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
                span,
            })
        } else {
            let span = lhs.span;
            self.expect(&TokenKind::Newline, "newline after expression")?;
            Ok(Stmt {
                kind: StmtKind::Expr(lhs),
                span,
            })
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, Diagnostic> {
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
                span,
            };
        }
        Ok(expr)
    }

    fn parse_and(&mut self) -> Result<Expr, Diagnostic> {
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
                span,
            };
        }
        Ok(expr)
    }

    fn parse_cmp(&mut self) -> Result<Expr, Diagnostic> {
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
                span,
            };
        }
        Ok(expr)
    }

    fn parse_add(&mut self) -> Result<Expr, Diagnostic> {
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
                span,
            };
        }
        Ok(expr)
    }

    fn parse_mul(&mut self) -> Result<Expr, Diagnostic> {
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
                span,
            };
        }
        Ok(expr)
    }

    fn parse_cast(&mut self) -> Result<Expr, Diagnostic> {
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
                span,
            };
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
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
                    span,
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
                    span,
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
                    span,
                })
            }
            TokenKind::Star => {
                self.advance();
                let inner = self.parse_unary()?;
                let span = tok.span.merge(inner.span);
                Ok(Expr {
                    kind: ExprKind::Deref(Box::new(inner)),
                    span,
                })
            }
            _ => self.parse_postfix(),
        }
    }

    fn looks_like_type_app(&self, callee_name: &str) -> bool {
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

    fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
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
                            span: expr.span.merge(end),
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
                            span,
                        };
                    }
                }
                TokenKind::LParen => {
                    let is_struct_init = matches!(
                        expr.kind,
                        ExprKind::Var(_) | ExprKind::TypeApp { .. }
                    ) && matches!(self.peek_kind(1), TokenKind::Ident(_))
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
                            span,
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
                            span,
                        };
                    }
                }
                TokenKind::Question => {
                    let end = self.advance().span;
                    let span = expr.span.merge(end);
                    expr = Expr {
                        kind: ExprKind::Try(Box::new(expr)),
                        span,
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
                            span,
                        };
                    } else {
                        let span = expr.span.merge(mspan);
                        expr = Expr {
                            kind: ExprKind::Field {
                                object: Box::new(expr),
                                field: member,
                            },
                            span,
                        };
                    }
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let tok = self.current().clone();
        match tok.kind {
            TokenKind::Int(v) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Int(v),
                    span: tok.span,
                })
            }
            TokenKind::Float(v) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Float(v),
                    span: tok.span,
                })
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Bool(true),
                    span: tok.span,
                })
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Bool(false),
                    span: tok.span,
                })
            }
            TokenKind::Str(s) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Str(s),
                    span: tok.span,
                })
            }
            TokenKind::SelfVal => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::SelfVal,
                    span: tok.span,
                })
            }
            TokenKind::Ident(name) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Var(name),
                    span: tok.span,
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
                    span: tok.span.merge(end),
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
                    span: tok.span.merge(end),
                })
            }
            TokenKind::LParen => {
                self.advance();
                if matches!(self.current().kind, TokenKind::RParen) {
                    let end = self.advance().span;
                    return Ok(Expr {
                        kind: ExprKind::Unit,
                        span: tok.span.merge(end),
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
