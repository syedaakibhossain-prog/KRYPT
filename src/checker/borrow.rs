use std::collections::{BTreeMap, HashMap};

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
            let info = self.lookup_var(&name).cloned().ok_or_else(|| {
                Diagnostic::error(format!("cannot find variable '{}'", name), span)
            })?;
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
        let track_root = {
            if let Some(info) = self.lookup_var(&name) {
                !matches!(info.ty, Type::Ref { .. })
            } else {
                false
            }
        };
        if track_root {
            if let Some(v) = self.lookup_var_mut(&name) {
                if is_mut {
                    if v.mut_borrowed || v.shared_borrows > 0 {
                        return Err(Diagnostic::error(
                            format!("cannot borrow '{}' as mutable because it is already borrowed", name),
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
        }
        Ok(target_ty)
    }


    pub(super) fn ensure_mut_receiver(
        &self,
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
                    if let Some(obj_ty) = self.expr_types.get(&(object.span.start, object.span.end)) {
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
                    if let Some(inner_ty) = self.expr_types.get(&(inner.span.start, inner.span.end)) {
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
        &self,
        name: &str,
        type_label: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        self.ensure_usable(name, span)?;
        let info = self.lookup_var(name).ok_or_else(|| {
            Diagnostic::error(format!("cannot find variable '{}' in scope", name), span)
        })?;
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

    pub(super) fn ensure_usable(&self, name: &str, span: Span) -> Result<(), Diagnostic> {
        let info = self.lookup_var(name).ok_or_else(|| {
            Diagnostic::error(format!("cannot find variable '{}' in scope", name), span)
        })?;
        match info.state {
            OwnershipState::Owned => Ok(()),
            OwnershipState::Moved(move_span) => Err(Diagnostic::error(
                format!(
                    "use of moved value '{}' (moved at line {})",
                    name, move_span.line
                ),
                span,
            )
            .with_hint(format!(
                "borrow with '&{}' or duplicate with '{}.clone()'",
                name, name
            ))),
            OwnershipState::MaybeMoved(move_span) => Err(Diagnostic::error(
                format!(
                    "use of possibly moved value '{}' (moved in branch at line {})",
                    name, move_span.line
                ),
                span,
            )),
        }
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
            if let Some(v) = self.lookup_var_mut(name) {
                v.state = OwnershipState::Moved(span);
            }
        } else if info.mut_borrowed {
            return Err(Diagnostic::error(
                format!("cannot read '{}' while it is mutably borrowed", name),
                span,
            ));
        }
        self.record_capture_if_outer(name, &info.ty, depth, span)?;
        Ok(info.ty)
    }

    pub(super) fn is_dyn_ref_type(ty: &Type) -> bool {
        matches!(ty, Type::Ref { inner, .. } if matches!(inner.as_ref(), Type::DynTrait(_)))
    }

    pub(super) fn type_expr_uses_self(te: &TypeExpr) -> bool {
        match &te.kind {
            TypeExprKind::Named(n, args) => n == "Self" || args.iter().any(Self::type_expr_uses_self),
            TypeExprKind::Ref { inner, .. }
            | TypeExprKind::Ptr { inner, .. }
            | TypeExprKind::Slice(inner) => Self::type_expr_uses_self(inner),
            TypeExprKind::Fn { params, ret } => {
                params.iter().any(Self::type_expr_uses_self) || Self::type_expr_uses_self(ret)
            }
            TypeExprKind::DynTrait(_) | TypeExprKind::Unit => false,
        }
    }

    pub(super) fn ensure_dyn_trait_resolved(&mut self, trait_name: &str, span: Span) -> Result<(), Diagnostic> {
        if self.dyn_traits.contains_key(trait_name) {
            return Ok(());
        }
        let trait_def = self
            .traits
            .get(trait_name)
            .cloned()
            .ok_or_else(|| Diagnostic::error(format!("unknown trait '{}'", trait_name), span))?;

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
        self.call_targets.insert(
            (span.start, span.end),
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
                        if !self.trait_impls.contains(&(trait_name.clone(), type_key.clone()))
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
                        self.dyn_coercions
                            .insert((span.start, span.end), (trait_name.clone(), type_key));
                        return Ok(());
                    }
                }
            }
        }
        self.expect_type(expected, actual, span)
    }

    pub(super) fn expect_type(&self, expected: &Type, actual: &Type, span: Span) -> Result<(), Diagnostic> {
        if expected == actual || *actual == Type::Never {
            return Ok(());
        }
        Err(Diagnostic::error(
            format!("type mismatch: expected '{}', found '{}'", expected, actual),
            span,
        ))
    }

    pub(super) fn record_expr_type(&mut self, span: Span, ty: Type) {
        self.expr_types.insert((span.start, span.end), ty);
    }

    pub(super) fn snapshot_states(&self) -> Vec<HashMap<String, OwnershipState>> {
        self.scopes
            .iter()
            .map(|s| s.iter().map(|(k, v)| (k.clone(), v.state.clone())).collect())
            .collect()
    }

    pub(super) fn restore_states(&mut self, snapshot: &[HashMap<String, OwnershipState>]) {
        for (scope, snap) in self.scopes.iter_mut().zip(snapshot.iter()) {
            for (k, st) in snap {
                if let Some(var) = scope.get_mut(k) {
                    var.state = st.clone();
                }
            }
        }
    }

    pub(super) fn merge_states(&self, merged: &mut [HashMap<String, OwnershipState>]) {
        for (scope, mscope) in self.scopes.iter().zip(merged.iter_mut()) {
            for (k, v) in scope {
                if let Some(mstate) = mscope.get_mut(k) {
                    match (&*mstate, &v.state) {
                        (OwnershipState::Owned, OwnershipState::Moved(sp))
                        | (OwnershipState::Owned, OwnershipState::MaybeMoved(sp)) => {
                            *mstate = OwnershipState::MaybeMoved(*sp);
                        }
                        (OwnershipState::Moved(sp), OwnershipState::Owned) => {
                            *mstate = OwnershipState::MaybeMoved(*sp);
                        }
                        _ => {}
                    }
                }
            }
        }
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
                    .with_hint("only Copy values (numbers, bool, str, &T) can be captured in closures"));
                }
                caps.insert(name.to_string(), ty.clone());
            }
        }
        Ok(())
    }

    pub(super) fn expr_has_captures(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Closure { .. } => {
                if let Some(cname) = self.closure_ids.get(&(expr.span.start, expr.span.end)) {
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
                    state: OwnershipState::Owned,
                    shared_borrows: 0,
                    mut_borrowed: false,
                    borrows_from: None,
                    has_captures: false,
                    is_borrowed_binding: false,
                },
            );
        }

        let saved_return = std::mem::replace(
            &mut self.current_return,
            expected_ret.clone().unwrap_or(Type::Unit),
        );
        let saved_expr_types = std::mem::take(&mut self.expr_types);
        let saved_let_types = std::mem::take(&mut self.let_types);
        let saved_call_targets = std::mem::take(&mut self.call_targets);
        let saved_struct_inits = std::mem::take(&mut self.struct_init_names);
        let saved_enum_variants = std::mem::take(&mut self.enum_variant_types);
        let saved_closure_ids = std::mem::take(&mut self.closure_ids);
        let saved_fn_value_refs = std::mem::take(&mut self.fn_value_refs);
        let saved_dyn_coercions = std::mem::take(&mut self.dyn_coercions);

        let body_res = self.check_expr(body, expected_ret.as_ref());
        self.current_return = saved_return;
        let body_ty = body_res?;
        let final_ret = if let Some(exp_r) = expected_ret {
            self.expect_or_coerce(&exp_r, &body_ty, body.span)?;
            exp_r
        } else {
            body_ty
        };

        let clos_info = FnTypeInfo {
            expr_types: std::mem::replace(&mut self.expr_types, saved_expr_types),
            let_types: std::mem::replace(&mut self.let_types, saved_let_types),
            call_targets: std::mem::replace(&mut self.call_targets, saved_call_targets),
            struct_init_names: std::mem::replace(&mut self.struct_init_names, saved_struct_inits),
            enum_variant_types: std::mem::replace(&mut self.enum_variant_types, saved_enum_variants),
            closure_ids: std::mem::replace(&mut self.closure_ids, saved_closure_ids),
            fn_value_refs: std::mem::replace(&mut self.fn_value_refs, saved_fn_value_refs),
            dyn_coercions: std::mem::replace(&mut self.dyn_coercions, saved_dyn_coercions),
        };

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
        self.closure_ids.insert((span.start, span.end), cname);

        let fn_ty = Type::Fn {
            params: resolved_params.into_iter().map(|(_, t)| t).collect(),
            ret: Box::new(final_ret),
        };
        self.register_generic_type(&fn_ty);
        Ok(fn_ty)
    }
}
