use crate::span::Diagnostic;
use crate::token::TokenKind;

use super::*;

impl<'a> Parser<'a> {
    pub(super) fn parse_module(&mut self) -> Result<Module, Diagnostic> {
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

    pub(super) fn parse_import(&mut self) -> Result<ImportDef, Diagnostic> {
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

    pub(super) fn parse_generic_params(&mut self) -> Result<Vec<GenericParam>, Diagnostic> {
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

    pub(super) fn parse_struct(&mut self) -> Result<StructDef, Diagnostic> {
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

        let end = self
            .expect(&TokenKind::Dedent, "dedent after struct body")?
            .span;
        Ok(StructDef {
            name,
            generics,
            fields,
            span: start.merge(end),
            module_ns: None,
        })
    }

    pub(super) fn parse_enum(&mut self) -> Result<EnumDef, Diagnostic> {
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

        let end = self
            .expect(&TokenKind::Dedent, "dedent after enum body")?
            .span;
        Ok(EnumDef {
            name,
            generics,
            variants,
            span: start.merge(end),
            module_ns: None,
        })
    }

    pub(super) fn parse_trait(&mut self) -> Result<TraitDef, Diagnostic> {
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

        let end = self
            .expect(&TokenKind::Dedent, "dedent after trait body")?
            .span;
        Ok(TraitDef {
            name,
            methods,
            span: start.merge(end),
        })
    }

    pub(super) fn parse_impl(&mut self) -> Result<ImplDef, Diagnostic> {
        let start = self.expect(&TokenKind::Impl, "'impl'")?.span;
        let generics = self.parse_generic_params()?;
        let (first_name, _) = self.expect_ident("type or trait name")?;
        let first_args = if matches!(self.current().kind, TokenKind::LBracket) {
            self.parse_type_arg_list()?
        } else {
            Vec::new()
        };

        let (trait_name, target_name, target_args) =
            if matches!(self.current().kind, TokenKind::For) {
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

        let end = self
            .expect(&TokenKind::Dedent, "dedent after impl body")?
            .span;
        Ok(ImplDef {
            generics,
            trait_name,
            target_name,
            target_args,
            methods,
            span: start.merge(end),
        })
    }

    pub(super) fn parse_extern_block(&mut self) -> Result<ExternBlock, Diagnostic> {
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
                format!(
                    "unsupported extern ABI \"{}\"; only \"C\" is supported",
                    abi
                ),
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

        let end = self
            .expect(&TokenKind::Dedent, "dedent after extern block")?
            .span;
        Ok(ExternBlock {
            abi,
            decls,
            span: start.merge(end),
        })
    }

    pub(super) fn parse_fn(
        &mut self,
        is_unsafe: bool,
        allow_self: bool,
    ) -> Result<FnDef, Diagnostic> {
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

    pub(super) fn parse_fn_params(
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

    pub(super) fn parse_type_arg_list(&mut self) -> Result<Vec<TypeExpr>, Diagnostic> {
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

    pub(super) fn parse_type(&mut self) -> Result<TypeExpr, Diagnostic> {
        let tok = self.current().clone();
        match tok.kind {
            TokenKind::LParen => {
                self.advance();
                let end = self
                    .expect(&TokenKind::RParen, "')' for unit type '()'")?
                    .span;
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
}
