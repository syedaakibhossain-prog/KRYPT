use std::collections::BTreeMap;

use crate::span::{Diagnostic, Span};
use crate::types::Type;

use super::*;

impl Checker {
    pub(super) fn check_persistent_borrow(
        &mut self,
        inner: &Expr,
        is_mut: bool,
        span: Span,
        out_owner: &mut Option<(String, bool)>,
    ) -> Result<Type, Diagnostic> {
        let mut cur = inner;
        let root_name = loop {
            match &cur.kind {
                ExprKind::Var(n) => break Some(n.clone()),
                ExprKind::SelfVal => break Some("self".to_string()),
                ExprKind::Field { object, .. } => cur = object.as_ref(),
                ExprKind::Deref(ptr) => cur = ptr.as_ref(),
                _ => break None,
            }
        };

        let Some(name) = root_name else {
            return Err(Diagnostic::error(
                "persistent borrows '&var' / '&mut var' must target a variable, field, or dereference",
                span,
            ));
        };

        if matches!(inner.kind, ExprKind::Var(_) | ExprKind::SelfVal) {
            self.ensure_usable(&name, span)?;
            let info = self
                .lookup_var(&name)
                .cloned()
                .ok_or_else(|| self.unknown_binding(&name, span))?;
            if is_mut {
                if !info.is_mut {
                    return Err(Diagnostic::error(
                        format!("cannot borrow immutable variable '{}' as mutable", name),
                        span,
                    )
                    .with_hint(format!("declare it with 'let mut {}'", name)));
                }
                if info.mut_borrowed || info.shared_borrows > 0 {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot borrow '{}' as mutable because it is already borrowed",
                            name
                        ),
                        span,
                    ));
                }
                if let Some(v) = self.lookup_var_mut(&name) {
                    v.mut_borrowed = true;
                }
            } else {
                if info.mut_borrowed {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot borrow '{}' as immutable because it is also borrowed as mutable",
                            name
                        ),
                        span,
                    ));
                }
                if let Some(v) = self.lookup_var_mut(&name) {
                    v.shared_borrows += 1;
                }
            }
            *out_owner = Some((name, is_mut));
            self.record_expr_type(inner.span, info.ty.clone());
            return Ok(info.ty);
        }

        // Field or Deref persistent borrow (e.g. `let r = &user.name` or `let r = &*tail`)
        let target_ty = self.check_expr_borrow_read(inner)?;
        if is_mut {
            self.ensure_mut_receiver(inner, &target_ty.to_string(), span)?;
        }
        if let Some(v) = self.lookup_var_mut(&name) {
            if is_mut {
                if v.mut_borrowed || v.shared_borrows > 0 {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot borrow '{}' as mutable because it is already borrowed",
                            name
                        ),
                        span,
                    ));
                }
                v.mut_borrowed = true;
            } else {
                if v.mut_borrowed {
                    return Err(Diagnostic::error(
                            format!("cannot borrow '{}' as immutable because it is also borrowed as mutable", name),
                            span,
                        ));
                }
                v.shared_borrows += 1;
            }
            *out_owner = Some((name, is_mut));
        }
        Ok(target_ty)
    }

    pub(super) fn ensure_mut_receiver(
        &mut self,
        receiver: &Expr,
        type_label: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let mut cur = receiver;
        loop {
            match &cur.kind {
                ExprKind::Var(name) => return self.ensure_mut_var(name, type_label, span),
                ExprKind::SelfVal => return self.ensure_mut_var("self", type_label, span),
                ExprKind::Field { object, .. } => {
                    if let Some(obj_ty) = self.info.expr_types.get(&object.span.id).map(|n| &n.ty) {
                        match obj_ty {
                            Type::Ref { is_mut: false, .. } => {
                                return Err(Diagnostic::error(
                                    format!(
                                        "cannot mutate '{}' through immutable reference '{}'",
                                        type_label, obj_ty
                                    ),
                                    span,
                                ));
                            }
                            Type::RawPtr { is_mut: false, .. } => {
                                return Err(Diagnostic::error(
                                    format!(
                                        "cannot mutate '{}' through const raw pointer '{}'",
                                        type_label, obj_ty
                                    ),
                                    span,
                                ));
                            }
                            _ => {}
                        }
                    }
                    cur = object.as_ref();
                }
                ExprKind::Deref(inner) => {
                    if let Some(inner_ty) = self.info.expr_types.get(&inner.span.id).map(|n| &n.ty)
                    {
                        match inner_ty {
                            Type::Ref { is_mut: false, .. } => {
                                return Err(Diagnostic::error(
                                    format!(
                                        "cannot mutate '{}' through immutable reference '{}'",
                                        type_label, inner_ty
                                    ),
                                    span,
                                ));
                            }
                            Type::RawPtr { is_mut: false, .. } => {
                                return Err(Diagnostic::error(
                                    format!(
                                        "cannot mutate '{}' through const raw pointer '{}'",
                                        type_label, inner_ty
                                    ),
                                    span,
                                ));
                            }
                            Type::RawPtr { is_mut: true, .. } => {
                                if self.unsafe_depth == 0 {
                                    return Err(Diagnostic::error(
                                        "dereference of raw pointer requires an 'unsafe:' block",
                                        span,
                                    ));
                                }
                                return Ok(());
                            }
                            _ => {}
                        }
                    }
                    cur = inner.as_ref();
                }
                _ => {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot mutate temporary or unsupported '{}' receiver expression",
                            type_label
                        ),
                        span,
                    ));
                }
            }
        }
    }

    pub(super) fn ensure_mut_var(
        &mut self,
        name: &str,
        type_label: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        self.ensure_usable(name, span)?;
        let info = self
            .lookup_var(name)
            .ok_or_else(|| self.unknown_binding(&name, span))?;
        if info.shared_borrows > 0 || info.mut_borrowed {
            return Err(Diagnostic::error(
                format!("cannot mutate '{}' while it is borrowed", name),
                span,
            ));
        }
        match &info.ty {
            Type::Ref { is_mut: true, .. } => Ok(()),
            Type::Ref { is_mut: false, .. } => Err(Diagnostic::error(
                format!("cannot call mutable method on immutable '&{}'", type_label),
                span,
            )),
            Type::Slice(_) => Err(Diagnostic::error(
                "cannot mutate elements of immutable slice '&[T]'",
                span,
            )),
            _ => {
                if !info.is_mut {
                    return Err(Diagnostic::error(
                        format!("cannot mutate immutable {} '{}'", type_label, name),
                        span,
                    ));
                }
                Ok(())
            }
        }
    }

    pub(super) fn unknown_binding(&self, name: &str, span: Span) -> Diagnostic {
        Diagnostic::error(format!("cannot find variable '{name}' in scope"), span)
            .with_code("K0201")
            .suggest(
                name,
                self.scopes.iter().rev().flat_map(|s| s.bindings.keys()),
            )
    }

    pub(super) fn ensure_usable(&mut self, name: &str, span: Span) -> Result<(), Diagnostic> {
        let info = self
            .lookup_var(name)
            .ok_or_else(|| self.unknown_binding(&name, span))?;
        if !info.ty.is_copy() {
            self.moves.read(info.id, span);
        }
        Ok(())
    }

    pub(super) fn consume_var(&mut self, name: &str, span: Span) -> Result<Type, Diagnostic> {
        self.ensure_usable(name, span)?;
        let (info, depth) = {
            let (i, d) = self.lookup_var_with_depth(name).unwrap();
            (i.clone(), d)
        };
        if !info.ty.is_copy() {
            if info.is_borrowed_binding {
                return Err(Diagnostic::error(
                    format!(
                        "cannot move non-Copy pattern binding '{}' out of borrowed match",
                        name
                    ),
                    span,
                )
                .with_hint(format!(
                    "borrow with '&{}' or duplicate with '{}.clone()'",
                    name, name
                )));
            }
            if info.shared_borrows > 0 || info.mut_borrowed {
                return Err(Diagnostic::error(
                    format!("cannot move out of '{}' because it is borrowed", name),
                    span,
                ));
            }
            self.moves.consume(info.id, span);
        } else if info.mut_borrowed {
            return Err(Diagnostic::error(
                format!("cannot read '{}' while it is mutably borrowed", name),
                span,
            ));
        }
        let spawn_kind = if info.ty.is_copy() {
            SpawnCaptureKind::Copy
        } else {
            SpawnCaptureKind::Move
        };
        self.record_spawn_capture(name, &info.ty, depth, spawn_kind, span)?;
        self.record_capture_if_outer(name, &info.ty, depth, span)?;
        Ok(info.ty)
    }

    pub(super) fn is_dyn_ref_type(ty: &Type) -> bool {
        matches!(ty, Type::Ref { inner, .. } if matches!(inner.as_ref(), Type::DynTrait(_)))
    }

    pub(super) fn type_expr_uses_self(te: &TypeExpr) -> bool {
        match &te.kind {
            TypeExprKind::Named(n, args) => {
                n == "Self" || args.iter().any(Self::type_expr_uses_self)
            }
            TypeExprKind::Ref { inner, .. }
            | TypeExprKind::Ptr { inner, .. }
            | TypeExprKind::Slice(inner) => Self::type_expr_uses_self(inner),
            TypeExprKind::Fn { params, ret } => {
                params.iter().any(Self::type_expr_uses_self) || Self::type_expr_uses_self(ret)
            }
            TypeExprKind::DynTrait(_) | TypeExprKind::Unit => false,
        }
    }

    pub(super) fn ensure_dyn_trait_resolved(
        &mut self,
        trait_name: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        if self.dyn_traits.contains_key(trait_name) {
            return Ok(());
        }
        let trait_def =
            self.traits.get(trait_name).cloned().ok_or_else(|| {
                Diagnostic::error(format!("unknown trait '{}'", trait_name), span)
            })?;

        let saved_self = self.current_self_ty.take();
        let saved_subst = std::mem::take(&mut self.current_type_subst);
        let mut methods = Vec::new();
        for m in &trait_def.methods {
            let receiver_mut = match m.receiver {
                Some(ReceiverKind::Ref { is_mut }) => is_mut,
                _ => {
                    self.current_self_ty = saved_self;
                    self.current_type_subst = saved_subst;
                    return Err(Diagnostic::error(
                        format!(
                            "trait '{}' cannot be used as 'dyn {}': method '{}' must take '&self' or '&mut self'",
                            trait_name, trait_name, m.name
                        ),
                        m.span,
                    ));
                }
            };
            if m.params.iter().any(|p| Self::type_expr_uses_self(&p.ty))
                || m.return_type
                    .as_ref()
                    .map(Self::type_expr_uses_self)
                    .unwrap_or(false)
            {
                self.current_self_ty = saved_self;
                self.current_type_subst = saved_subst;
                return Err(Diagnostic::error(
                    format!(
                        "trait '{}' cannot be used as 'dyn {}': method '{}' references 'Self'",
                        trait_name, trait_name, m.name
                    ),
                    m.span,
                ));
            }
            let mut params = Vec::new();
            for p in &m.params {
                params.push(self.resolve_type(&p.ty)?);
            }
            let return_type = match &m.return_type {
                Some(rt) => self.resolve_type(rt)?,
                None => Type::Unit,
            };
            methods.push(DynTraitMethod {
                name: m.name.clone(),
                receiver_mut,
                params,
                return_type,
            });
        }
        self.current_self_ty = saved_self;
        self.current_type_subst = saved_subst;
        self.dyn_traits.insert(trait_name.to_string(), methods);
        Ok(())
    }

    pub(super) fn ensure_trait_methods_compiled(
        &mut self,
        trait_name: &str,
        concrete: &Type,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let type_key = base_type_name(concrete);
        let raw_name = type_key.split("__").next().unwrap_or(&type_key).to_string();
        let method_names: Vec<String> = self
            .traits
            .get(trait_name)
            .map(|td| td.methods.iter().map(|m| m.name.clone()).collect())
            .unwrap_or_default();
        for mname in method_names {
            let c_name = method_c_name(&type_key, &mname);
            if self.mono_fn_set.contains(&c_name) {
                continue;
            }
            let tpl = self
                .method_templates
                .iter()
                .find(|t| {
                    (t.target_name == type_key || t.target_name == raw_name)
                        && t.fn_def.name == mname
                        && t.fn_def.receiver.is_some()
                })
                .cloned()
                .ok_or_else(|| {
                    Diagnostic::error(
                        format!(
                            "type '{}' is missing method '{}' for trait '{}'",
                            concrete, mname, trait_name
                        ),
                        span,
                    )
                })?;
            let mut subst = BTreeMap::new();
            if !tpl.impl_generics.is_empty() {
                if let Some(gs) = self.generic_structs.get(&raw_name) {
                    if let Some(sinfo) = self.structs.get(&type_key) {
                        for (fdef, (_, concrete_fty)) in gs.fields.iter().zip(sinfo.fields.iter()) {
                            unify_type_expr(&fdef.ty, concrete_fty, &mut subst);
                        }
                    }
                } else if let Some(ge) = self.generic_enums.get(&raw_name) {
                    if let Some(einfo) = self.enums.get(&type_key) {
                        for (vdef, vinfo) in ge.variants.iter().zip(einfo.variants.iter()) {
                            for (ft, cft) in vdef.fields.iter().zip(vinfo.fields.iter()) {
                                unify_type_expr(ft, cft, &mut subst);
                            }
                        }
                    }
                }
            }
            self.check_fn(&tpl.fn_def, Some(concrete.clone()), subst, c_name)?;
        }
        Ok(())
    }

    pub(super) fn check_dyn_method_call(
        &mut self,
        recv_ty: &Type,
        trait_name: &str,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        self.ensure_dyn_trait_resolved(trait_name, span)?;
        let recv_is_mut = matches!(recv_ty, Type::Ref { is_mut: true, .. });
        let dyn_method = self
            .dyn_traits
            .get(trait_name)
            .and_then(|ms| ms.iter().find(|m| m.name == method))
            .cloned()
            .ok_or_else(|| {
                Diagnostic::error(
                    format!("trait '{}' has no method '{}'", trait_name, method),
                    span,
                )
            })?;

        if dyn_method.receiver_mut && !recv_is_mut {
            return Err(Diagnostic::error(
                format!(
                    "cannot call '&mut self' method '{}' on immutable '&dyn {}'",
                    method, trait_name
                ),
                span,
            ));
        }
        if args.len() != dyn_method.params.len() {
            return Err(Diagnostic::error(
                format!(
                    "method '{}' on 'dyn {}' expects {} argument(s), got {}",
                    method,
                    trait_name,
                    dyn_method.params.len(),
                    args.len()
                ),
                span,
            ));
        }
        for (arg, pty) in args.iter().zip(dyn_method.params.iter()) {
            let aty = self.check_expr(arg, Some(pty))?;
            self.expect_or_coerce(pty, &aty, arg.span)?;
        }
        self.info.call_targets.insert(
            span.id,
            CallTarget::DynMethod {
                trait_name: trait_name.to_string(),
                method: method.to_string(),
            },
        );
        Ok(dyn_method.return_type)
    }

    pub(super) fn expect_or_coerce(
        &mut self,
        expected: &Type,
        actual: &Type,
        span: Span,
    ) -> Result<(), Diagnostic> {
        if expected == actual || *actual == Type::Never {
            return Ok(());
        }
        if let Type::Ref {
            is_mut: exp_mut,
            inner: exp_inner,
        } = expected
        {
            if let Type::DynTrait(trait_name) = exp_inner.as_ref() {
                if let Type::Ref {
                    is_mut: act_mut,
                    inner: act_inner,
                } = actual
                {
                    if *exp_mut && !*act_mut {
                        return Err(Diagnostic::error(
                            format!(
                                "cannot coerce immutable reference '{}' to '&mut dyn {}'",
                                actual, trait_name
                            ),
                            span,
                        ));
                    }
                    if let Type::DynTrait(act_trait) = act_inner.as_ref() {
                        if act_trait == trait_name {
                            return Ok(());
                        }
                    } else {
                        let concrete = act_inner.as_ref();
                        let type_key = base_type_name(concrete);
                        let raw_name = type_key.split("__").next().unwrap_or(&type_key).to_string();
                        if !self
                            .trait_impls
                            .contains(&(trait_name.clone(), type_key.clone()))
                            && !self.trait_impls.contains(&(trait_name.clone(), raw_name))
                        {
                            return Err(Diagnostic::error(
                                format!(
                                    "type '{}' does not implement trait '{}'",
                                    concrete, trait_name
                                ),
                                span,
                            ));
                        }
                        self.ensure_dyn_trait_resolved(trait_name, span)?;
                        self.ensure_trait_methods_compiled(trait_name, concrete, span)?;
                        self.dyn_vtable_impls
                            .insert((trait_name.clone(), type_key.clone()), concrete.clone());
                        self.info
                            .dyn_coercions
                            .insert(span.id, (trait_name.clone(), type_key));
                        return Ok(());
                    }
                }
            }
        }
        self.expect_type(expected, actual, span)
    }

    pub(super) fn expect_type(
        &self,
        expected: &Type,
        actual: &Type,
        span: Span,
    ) -> Result<(), Diagnostic> {
        if expected == actual || *actual == Type::Never {
            return Ok(());
        }
        Err(Diagnostic::error(
            format!("type mismatch: expected '{}', found '{}'", expected, actual),
            span,
        )
        .with_code("K0203"))
    }

    pub(super) fn record_expr_type(&mut self, span: Span, ty: Type) {
        self.info.expr_types.insert(span.id, TypedNode { span, ty });
    }

    pub(super) fn record_capture_if_outer(
        &mut self,
        name: &str,
        ty: &Type,
        var_depth: usize,
        span: Span,
    ) -> Result<(), Diagnostic> {
        for (boundary, caps) in self.closure_captures.iter_mut() {
            if var_depth < *boundary {
                if !ty.is_copy() {
                    return Err(Diagnostic::error(
                        format!(
                            "closure cannot capture non-Copy variable '{}' by value",
                            name
                        ),
                        span,
                    )
                    .with_hint(
                        "only Copy values (numbers, bool, str, &T) can be captured in closures",
                    ));
                }
                caps.insert(name.to_string(), ty.clone());
            }
        }
        Ok(())
    }

    pub(super) fn expr_has_captures(&self, expr: &Expr) -> bool {
        // Calling a captured function does not make its scalar result a closure.
        if self.info.expr_types.get(&expr.span.id).is_some_and(|n| {
            n.ty.is_numeric() || matches!(n.ty, Type::Bool | Type::Unit | Type::OwnedString)
        }) {
            return false;
        }
        match &expr.kind {
            ExprKind::Closure { .. } => {
                if let Some(cname) = self.info.closure_ids.get(&expr.span.id) {
                    self.closures
                        .iter()
                        .find(|c| &c.c_name == cname)
                        .map_or(false, |c| !c.captures.is_empty())
                } else {
                    false
                }
            }
            ExprKind::Var(name) => self.lookup_var(name).map_or(false, |v| v.has_captures),
            ExprKind::StructInit { fields, .. } => {
                fields.iter().any(|(_, e)| self.expr_has_captures(e))
            }
            ExprKind::VecLit(elems) => elems.iter().any(|e| self.expr_has_captures(e)),
            ExprKind::Call { callee, args } => {
                self.expr_has_captures(callee) || args.iter().any(|a| self.expr_has_captures(a))
            }
            _ => false,
        }
    }

    pub(super) fn check_fn_arg_with_params(
        &mut self,
        arg: &Expr,
        param_types: &[Type],
        expected_ret: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        if let ExprKind::Closure { params, ret, body } = &arg.kind {
            let fty = self.check_closure(
                params,
                ret.as_ref(),
                body,
                None,
                Some((param_types, expected_ret)),
                arg.span,
            )?;
            self.register_generic_type(&fty);
            self.record_expr_type(arg.span, fty.clone());
            return Ok(fty);
        }
        let expected_fn = expected_ret.map(|r| Type::Fn {
            params: param_types.to_vec(),
            ret: Box::new(r.clone()),
        });
        let actual = self.check_expr(arg, expected_fn.as_ref())?;
        match &actual {
            Type::Fn { params, ret } => {
                if params.len() != param_types.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "expected function taking {} parameter(s), found {}",
                            param_types.len(),
                            params.len()
                        ),
                        arg.span,
                    ));
                }
                for (ep, ap) in param_types.iter().zip(params.iter()) {
                    self.expect_type(ep, ap, arg.span)?;
                }
                if let Some(er) = expected_ret {
                    self.expect_type(er, ret, arg.span)?;
                }
                Ok(actual)
            }
            other => Err(Diagnostic::error(
                format!("expected a function or closure, found '{}'", other),
                arg.span,
            )),
        }
    }

    pub(super) fn check_closure(
        &mut self,
        params: &[(String, Option<TypeExpr>)],
        ret_ann: Option<&TypeExpr>,
        body: &Expr,
        expected: Option<&Type>,
        param_hint: Option<(&[Type], Option<&Type>)>,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        let (hint_params, hint_ret): (Option<&[Type]>, Option<Type>) =
            if let Some((hp, hr)) = param_hint {
                (Some(hp), hr.cloned())
            } else if let Some(Type::Fn {
                params: ep,
                ret: er,
            }) = expected
            {
                (Some(ep.as_slice()), Some((**er).clone()))
            } else {
                (None, None)
            };

        if let Some(hp) = hint_params {
            if hp.len() != params.len() {
                return Err(Diagnostic::error(
                    format!(
                        "closure has {} parameter(s), expected {}",
                        params.len(),
                        hp.len()
                    ),
                    span,
                ));
            }
        }

        let mut resolved_params = Vec::new();
        for (i, (pname, pte)) in params.iter().enumerate() {
            let pty = match pte {
                Some(te) => self.resolve_type(te)?,
                None => hint_params
                    .and_then(|hp| hp.get(i).cloned())
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!(
                                "cannot infer type for closure parameter '{}'; annotate as '{}: Type'",
                                pname, pname
                            ),
                            span,
                        )
                    })?,
            };
            self.register_generic_type(&pty);
            resolved_params.push((pname.clone(), pty));
        }

        let expected_ret = match ret_ann {
            Some(te) => Some(self.resolve_type(te)?),
            None => hint_ret,
        };

        let boundary = self.scopes.len();
        self.closure_captures.push((boundary, BTreeMap::new()));
        self.push_scope();
        for (pname, pty) in &resolved_params {
            self.insert_var(
                pname.clone(),
                VarInfo {
                    ty: pty.clone(),
                    is_mut: false,
                    id: LocalId::default(),
                    shared_borrows: 0,
                    mut_borrowed: false,
                    origin: Origin::Unknown,
                    has_captures: false,
                    is_borrowed_binding: false,
                },
            );
        }

        let saved_return = std::mem::replace(
            &mut self.current_return,
            expected_ret.clone().unwrap_or(Type::Unit),
        );
        let saved_info = std::mem::take(&mut self.info);

        let body_res = self.check_expr(body, expected_ret.as_ref());
        self.current_return = saved_return;
        let body_ty = body_res?;
        let final_ret = if let Some(exp_r) = expected_ret {
            self.expect_or_coerce(&exp_r, &body_ty, body.span)?;
            exp_r
        } else {
            body_ty
        };

        let clos_info = std::mem::replace(&mut self.info, saved_info);

        self.pop_scope();
        let (_, caps_map) = self.closure_captures.pop().unwrap();

        let cname = format!("_kr_clos_{}", self.closures.len() + 1);
        let captures: Vec<(String, Type)> = caps_map.into_iter().collect();
        self.closures.push(ClosureDef {
            c_name: cname.clone(),
            params: resolved_params.clone(),
            return_type: final_ret.clone(),
            captures,
            body: body.clone(),
            info: clos_info,
        });
        self.info.closure_ids.insert(span.id, cname);

        let fn_ty = Type::Fn {
            params: resolved_params.into_iter().map(|(_, t)| t).collect(),
            ret: Box::new(final_ret),
        };
        self.register_generic_type(&fn_ty);
        Ok(fn_ty)
    }

    pub(super) fn expr_root_var(expr: &Expr) -> Option<&str> {
        let mut cur = expr;
        loop {
            match &cur.kind {
                ExprKind::Var(n) => return Some(n.as_str()),
                ExprKind::SelfVal => return Some("self"),
                ExprKind::Field { object, .. } => cur = object.as_ref(),
                ExprKind::Deref(inner) => cur = inner.as_ref(),
                _ => return None,
            }
        }
    }

    // Return values can hide references in user-defined types. Follow stored
    // fields, but not function signatures, and stop at recursive type cycles.
    pub(super) fn stores_reference(&self, ty: &Type, seen: &mut BTreeSet<Type>) -> bool {
        if !seen.insert(ty.clone()) {
            return false;
        }
        match ty {
            Type::Ref { .. } | Type::Slice(_) => true,
            Type::Vec(t)
            | Type::Box(t)
            | Type::Option(t)
            | Type::JoinHandle(t)
            | Type::Channel(t)
            | Type::Mutex(t) => self.stores_reference(t, seen),
            Type::Result(a, b) | Type::HashMap(a, b) => {
                self.stores_reference(a, seen) || self.stores_reference(b, seen)
            }
            Type::Struct(name) => self
                .structs
                .get(name)
                .is_some_and(|s| s.fields.iter().any(|(_, t)| self.stores_reference(t, seen))),
            Type::Enum(name) => self.enums.get(name).is_some_and(|e| {
                e.variants
                    .iter()
                    .flat_map(|v| &v.fields)
                    .any(|t| self.stores_reference(t, seen))
            }),
            _ => false,
        }
    }

    // A borrow of the parameter's stack slot is different from forwarding
    // the pointer stored in that slot. Track the original binding across aliases.
    pub(super) fn borrow_origin(&self, expr: &Expr) -> Origin {
        match &expr.kind {
            ExprKind::Str(_) => Origin::Static,
            ExprKind::Var(_) | ExprKind::SelfVal => Self::expr_root_var(expr)
                .and_then(|name| self.lookup_var(name))
                .map_or(Origin::Unknown, |v| v.origin),
            ExprKind::Borrow { expr: inner, .. } => Self::expr_root_var(inner)
                .and_then(|name| self.lookup_var(name))
                .map_or(Origin::Unknown, |v| Origin::Local(v.id)),
            ExprKind::MethodCall {
                receiver, method, ..
            } if matches!(method.as_str(), "as_str" | "as_slice" | "at") => {
                let Some(root) = Self::expr_root_var(receiver).and_then(|n| self.lookup_var(n))
                else {
                    return Origin::Unknown;
                };
                if matches!(root.ty, Type::Ref { .. } | Type::Slice(_)) {
                    root.origin
                } else {
                    Origin::Local(root.id)
                }
            }
            _ => Origin::Unknown,
        }
    }

    pub(super) fn retain_view(&mut self, value: &Expr) -> Result<(), Diagnostic> {
        let mut loans = Vec::new();
        match &value.kind {
            ExprKind::MethodCall {
                receiver, method, ..
            } if matches!(method.as_str(), "as_str" | "as_slice" | "at") => {
                loans.push((receiver.as_ref(), false));
            }
            ExprKind::Call { args, .. } | ExprKind::MethodCall { args, .. } => {
                for arg in args {
                    if let ExprKind::Borrow { expr, is_mut } = &arg.kind {
                        loans.push((expr.as_ref(), *is_mut));
                    }
                }
            }
            _ => {}
        }
        for (root, exclusive) in loans {
            let Some(name) = Self::expr_root_var(root) else {
                return Err(Diagnostic::error(
                    "cannot keep a reference to a temporary",
                    root.span,
                ));
            };
            let Some(v) = self.lookup_var_mut(name) else {
                continue;
            };
            if v.mut_borrowed || (exclusive && v.shared_borrows != 0) {
                return Err(Diagnostic::error(
                    format!("cannot borrow '{}' while already borrowed", name),
                    root.span,
                ));
            }
            if exclusive {
                v.mut_borrowed = true;
            } else {
                v.shared_borrows += 1;
            }
            self.retain_loan(name, exclusive);
        }
        Ok(())
    }

    // Direct argument loans last until the call. The second read also
    // catches a subsequent argument moving an earlier borrow's owner.
    pub(super) fn check_argument_loans(&mut self, args: &[Expr]) -> Result<(), Diagnostic> {
        if args.len() < 2 {
            return Ok(());
        }
        let mut roots = BTreeMap::new();
        for arg in args {
            let ExprKind::Borrow { expr, is_mut } = &arg.kind else {
                continue;
            };
            let Some(root) = Self::expr_root_var(expr) else {
                continue;
            };
            if let Some(previous) = roots.insert(root, *is_mut) {
                if previous || *is_mut {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot borrow '{}' twice in one call with a mutable borrow",
                            root
                        ),
                        arg.span,
                    ));
                }
            }
            self.ensure_usable(root, arg.span)?;
        }
        Ok(())
    }

    pub(super) fn contains_borrowed_refs(ty: &Type) -> bool {
        match ty {
            Type::Ref { .. } | Type::Slice(_) => true,
            Type::Vec(t)
            | Type::Box(t)
            | Type::Option(t)
            | Type::JoinHandle(t)
            | Type::Channel(t)
            | Type::Mutex(t) => Self::contains_borrowed_refs(t),
            Type::Result(a, b) | Type::HashMap(a, b) => {
                Self::contains_borrowed_refs(a) || Self::contains_borrowed_refs(b)
            }
            Type::Fn { params, ret } => {
                params.iter().any(Self::contains_borrowed_refs) || Self::contains_borrowed_refs(ret)
            }
            _ => false,
        }
    }

    pub(super) fn contains_join_handle(ty: &Type) -> bool {
        match ty {
            Type::JoinHandle(_) => true,
            Type::Vec(t) | Type::Box(t) | Type::Option(t) | Type::Ref { inner: t, .. } => {
                Self::contains_join_handle(t)
            }
            Type::Result(a, b) | Type::HashMap(a, b) => {
                Self::contains_join_handle(a) || Self::contains_join_handle(b)
            }
            _ => false,
        }
    }

    pub(super) fn is_send(&self, ty: &Type) -> bool {
        match ty {
            Type::Unit
            | Type::Bool
            | Type::I8
            | Type::I16
            | Type::I32
            | Type::I64
            | Type::Isize
            | Type::U8
            | Type::U16
            | Type::U32
            | Type::U64
            | Type::Usize
            | Type::F32
            | Type::F64
            | Type::Str
            | Type::OwnedString
            | Type::Tensor
            | Type::DenseModel
            | Type::Never => true,
            Type::Vec(t) | Type::Box(t) | Type::Option(t) | Type::JoinHandle(t) => self.is_send(t),
            Type::Result(a, b) | Type::HashMap(a, b) => self.is_send(a) && self.is_send(b),
            Type::Channel(t) | Type::Mutex(t) => {
                self.is_send(t) && !Self::contains_borrowed_refs(t)
            }
            Type::Ref {
                is_mut: false,
                inner,
            }
            | Type::Slice(inner) => self.is_sync(inner),
            Type::Ref {
                is_mut: true,
                inner,
            } => self.is_send(inner),
            Type::Struct(sname) => self
                .structs
                .get(sname)
                .map_or(false, |s| s.fields.iter().all(|(_, fty)| self.is_send(fty))),
            Type::Enum(ename) => self.enums.get(ename).map_or(false, |e| {
                e.variants
                    .iter()
                    .all(|v| v.fields.iter().all(|fty| self.is_send(fty)))
            }),
            Type::RawPtr { .. }
            | Type::Fn { .. }
            | Type::DynTrait(_)
            | Type::TypeParam(_)
            | Type::Tape
            | Type::Var => false,
        }
    }

    pub(super) fn is_sync(&self, ty: &Type) -> bool {
        match ty {
            Type::Unit
            | Type::Bool
            | Type::I8
            | Type::I16
            | Type::I32
            | Type::I64
            | Type::Isize
            | Type::U8
            | Type::U16
            | Type::U32
            | Type::U64
            | Type::Usize
            | Type::F32
            | Type::F64
            | Type::Str
            | Type::OwnedString
            | Type::Tensor
            | Type::DenseModel
            | Type::Never => true,
            Type::Vec(t) | Type::Box(t) | Type::Option(t) | Type::Slice(t) => self.is_sync(t),
            Type::Result(a, b) | Type::HashMap(a, b) => self.is_sync(a) && self.is_sync(b),
            Type::Channel(t) | Type::Mutex(t) => {
                self.is_send(t) && !Self::contains_borrowed_refs(t)
            }
            Type::Ref {
                is_mut: false,
                inner,
            } => self.is_sync(inner),
            Type::Struct(sname) => self
                .structs
                .get(sname)
                .map_or(false, |s| s.fields.iter().all(|(_, fty)| self.is_sync(fty))),
            Type::Enum(ename) => self.enums.get(ename).map_or(false, |e| {
                e.variants
                    .iter()
                    .all(|v| v.fields.iter().all(|fty| self.is_sync(fty)))
            }),
            Type::JoinHandle(_)
            | Type::Tape
            | Type::Var
            | Type::Ref { is_mut: true, .. }
            | Type::RawPtr { .. }
            | Type::Fn { .. }
            | Type::DynTrait(_)
            | Type::TypeParam(_) => false,
        }
    }

    pub(super) fn record_spawn_capture(
        &mut self,
        name: &str,
        ty: &Type,
        var_depth: usize,
        requested_kind: SpawnCaptureKind,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Some(&(par_depth, spawn_depth, _)) = self.spawn_captures.last() else {
            return Ok(());
        };
        if self.lookup_var(name).is_some_and(|v| v.has_captures) {
            return Err(Diagnostic::error(
                "cannot send a capturing closure to a spawned task",
                span,
            ));
        }
        if var_depth >= spawn_depth {
            return Ok(());
        }
        if var_depth >= par_depth && matches!(ty, Type::Slice(_) | Type::Str) {
            return Err(Diagnostic::error(
                "borrowed view captured by spawn must outlive the parallel block",
                span,
            ));
        }

        let final_kind = if requested_kind == SpawnCaptureKind::MutRef {
            if var_depth >= par_depth {
                return Err(Diagnostic::error(
                    format!(
                        "variable '{}' mutably borrowed by 'spawn' must be declared outside the 'parallel:' block",
                        name
                    ),
                    span,
                ));
            }
            if !self.is_send(ty) {
                return Err(Diagnostic::error(
                    format!(
                        "type '{}' of '{}' cannot cross threads safely (not Send)",
                        ty, name
                    ),
                    span,
                ));
            }
            if let Some(existing) = self.spawn_captures.last().unwrap().2.get(name) {
                if existing.kind == SpawnCaptureKind::MutRef {
                    return Ok(());
                }
            }
            if let Some(v) = self.lookup_var_mut(name) {
                if v.mut_borrowed || v.shared_borrows > 0 {
                    return Err(Diagnostic::error(
                        format!("cannot borrow '{}' as mutable in 'spawn' because it is already borrowed", name),
                        span,
                    ));
                }
                v.mut_borrowed = true;
            }
            if let Some(pb) = self.parallel_borrows.last_mut() {
                pb.push((name.to_string(), true));
            }
            SpawnCaptureKind::MutRef
        } else if ty.is_copy() {
            if let Type::Ref {
                is_mut: false,
                inner,
            } = ty
            {
                if var_depth >= par_depth {
                    return Err(Diagnostic::error(
                        format!(
                            "reference '{}' captured by 'spawn' may not outlive 'parallel:'",
                            name
                        ),
                        span,
                    ));
                }
                if !self.is_sync(inner) {
                    return Err(Diagnostic::error(
                        format!(
                            "type '{}' cannot be shared across threads cleanly (not Sync)",
                            inner
                        ),
                        span,
                    ));
                }
            } else if !self.is_send(ty) {
                return Err(Diagnostic::error(
                    format!(
                        "type '{}' of '{}' cannot be sent across threads (not Send)",
                        ty, name
                    ),
                    span,
                ));
            }
            SpawnCaptureKind::Copy
        } else {
            match requested_kind {
                SpawnCaptureKind::Copy => unreachable!(),
                SpawnCaptureKind::Move => {
                    if !self.is_send(ty) {
                        return Err(Diagnostic::error(
                            format!(
                                "type '{}' of '{}' cannot be moved into 'spawn' (not Send)",
                                ty, name
                            ),
                            span,
                        ));
                    }
                    SpawnCaptureKind::Move
                }
                SpawnCaptureKind::SharedRef => {
                    if var_depth >= par_depth {
                        return Err(Diagnostic::error(
                            format!(
                                "variable '{}' borrowed by 'spawn' must be declared outside the 'parallel:' block",
                                name
                            ),
                            span,
                        ));
                    }
                    if !self.is_sync(ty) {
                        return Err(Diagnostic::error(
                            format!(
                                "type '{}' of '{}' cannot be shared across threads (not Sync)",
                                ty, name
                            ),
                            span,
                        ));
                    }
                    if let Some(existing) = self.spawn_captures.last().unwrap().2.get(name) {
                        if existing.kind == SpawnCaptureKind::SharedRef {
                            return Ok(());
                        }
                    }
                    if let Some(v) = self.lookup_var_mut(name) {
                        v.shared_borrows += 1;
                    }
                    if let Some(pb) = self.parallel_borrows.last_mut() {
                        pb.push((name.to_string(), false));
                    }
                    SpawnCaptureKind::SharedRef
                }
                SpawnCaptureKind::MutRef => {
                    if var_depth >= par_depth {
                        return Err(Diagnostic::error(
                            format!(
                                "variable '{}' mutably borrowed by 'spawn' must be declared outside the 'parallel:' block",
                                name
                            ),
                            span,
                        ));
                    }
                    if !self.is_send(ty) {
                        return Err(Diagnostic::error(
                            format!(
                                "type '{}' of '{}' cannot cross threads safely (not Send)",
                                ty, name
                            ),
                            span,
                        ));
                    }
                    if let Some(v) = self.lookup_var_mut(name) {
                        v.mut_borrowed = true;
                    }
                    if let Some(pb) = self.parallel_borrows.last_mut() {
                        pb.push((name.to_string(), true));
                    }
                    SpawnCaptureKind::MutRef
                }
            }
        };

        if let Some((_, _, map)) = self.spawn_captures.last_mut() {
            map.entry(name.to_string()).or_insert(SpawnCapture {
                name: name.to_string(),
                ty: ty.clone(),
                kind: final_kind,
            });
        }
        Ok(())
    }

    pub(super) fn upgrade_spawn_field_mut_borrow(
        &mut self,
        inner: &Expr,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Some(&(par_depth, spawn_depth, _)) = self.spawn_captures.last() else {
            return Ok(());
        };
        let Some(root_name) = Self::expr_root_var(inner) else {
            return Ok(());
        };
        let root_name = root_name.to_string();
        let Some((info, depth)) = self.lookup_var_with_depth(&root_name) else {
            return Ok(());
        };
        let ty = info.ty.clone();
        let sb = info.shared_borrows;
        let mb = info.mut_borrowed;
        if depth >= spawn_depth || ty.is_copy() {
            return Ok(());
        }
        if depth >= par_depth {
            return Err(Diagnostic::error(
                format!(
                    "variable '{}' mutably borrowed by 'spawn' must be declared outside the 'parallel:' block",
                    root_name
                ),
                span,
            ));
        }
        if !self.is_send(&ty) {
            return Err(Diagnostic::error(
                format!(
                    "type '{}' of '{}' cannot cross threads safely (not Send)",
                    ty, root_name
                ),
                span,
            ));
        }
        if mb || sb > 1 {
            return Err(Diagnostic::error(
                format!(
                    "cannot mutably borrow '{}' in 'spawn' because it is already borrowed",
                    root_name
                ),
                span,
            ));
        }
        // Upgrade the SharedRef acquired during check_expr_borrow_read into MutRef
        if let Some(v) = self.lookup_var_mut(&root_name) {
            if v.shared_borrows > 0 {
                v.shared_borrows -= 1;
            }
            v.mut_borrowed = true;
        }
        if let Some(pb) = self.parallel_borrows.last_mut() {
            if let Some(entry) = pb
                .iter_mut()
                .rev()
                .find(|(n, is_m)| n == &root_name && !*is_m)
            {
                entry.1 = true;
            } else {
                pb.push((root_name.clone(), true));
            }
        }
        if let Some((_, _, map)) = self.spawn_captures.last_mut() {
            if let Some(cap) = map.get_mut(&root_name) {
                cap.kind = SpawnCaptureKind::MutRef;
            }
        }
        Ok(())
    }

    pub(super) fn check_spawn_expr(
        &mut self,
        inner: &Expr,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        let Some(&par_depth) = self.parallel_scopes.last() else {
            return Err(Diagnostic::error(
                "'spawn' can only be used inside a 'parallel:' block",
                span,
            ));
        };
        self.needs_threads = true;

        let spawn_depth = self.scopes.len();
        self.spawn_captures
            .push((par_depth, spawn_depth, BTreeMap::new()));
        self.push_scope();

        let saved_loop = std::mem::take(&mut self.loop_depth);
        let saved_info = std::mem::take(&mut self.info);

        let res_ty = self.check_expr(inner, None);
        self.loop_depth = saved_loop;

        let spawn_info = std::mem::replace(&mut self.info, saved_info);

        self.pop_scope();
        let (_, _, caps_map) = self.spawn_captures.pop().unwrap();

        let res_ty = res_ty?;
        if Self::contains_join_handle(&res_ty)
            || Self::contains_borrowed_refs(&res_ty)
            || self.stores_reference(&res_ty, &mut BTreeSet::new())
            || res_ty == Type::Str
        {
            return Err(Diagnostic::error(
                format!(
                    "spawned task return type '{}' cannot contain JoinHandle or borrowed references",
                    res_ty
                ),
                span,
            ));
        }
        if !self.is_send(&res_ty) {
            return Err(Diagnostic::error(
                format!("spawned task return type '{}' must be Send", res_ty),
                span,
            ));
        }

        let cname = format!("_kr_spawn_{}", self.spawns.len() + 1);
        let captures: Vec<SpawnCapture> = caps_map.into_values().collect();
        self.spawns.push(SpawnDef {
            c_name: cname.clone(),
            expr: inner.clone(),
            result_ty: res_ty.clone(),
            captures,
            info: spawn_info,
        });
        self.info.spawn_ids.insert(span.id, cname);

        let jh_ty = Type::JoinHandle(Box::new(res_ty));
        self.register_generic_type(&jh_ty);
        Ok(jh_ty)
    }
}
