use std::collections::BTreeSet;

use crate::span::{Diagnostic, Span};
use crate::types::Type;

use super::*;

impl Checker {
    pub(super) fn check_block(&mut self, stmts: &[Stmt]) -> Result<(), Diagnostic> {
        self.push_scope();
        let saved_site = self.moves.site;
        for stmt in stmts {
            self.moves.site = Some(stmt.span.id);
            self.check_stmt(stmt)?;
        }
        self.moves.site = saved_site;
        self.pop_scope();
        Ok(())
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Result<(), Diagnostic> {
        match &stmt.kind {
            StmtKind::Let {
                name,
                is_mut,
                ty,
                value,
            } => {
                let annotated = match ty {
                    Some(te) => {
                        let resolved = self.resolve_type(te)?;
                        self.register_generic_type(&resolved);
                        Some(resolved)
                    }
                    None => None,
                };

                let mut borrows_from = None;
                let val_ty = if let ExprKind::Borrow {
                    is_mut: borrow_mut,
                    expr: inner,
                } = &value.kind
                {
                    if let Some(Type::Slice(elem)) = &annotated {
                        if !*borrow_mut {
                            let inner_ty = self.check_persistent_borrow(
                                inner,
                                false,
                                value.span,
                                &mut borrows_from,
                            )?;
                            match inner_ty {
                                Type::Vec(velem) if &velem == elem => {
                                    let sl = Type::Slice(elem.clone());
                                    self.record_expr_type(value.span, sl.clone());
                                    sl
                                }
                                _ => {
                                    return Err(Diagnostic::error(
                                        format!(
                                            "cannot borrow '{}' as slice '&[{}]'",
                                            inner_ty, elem
                                        ),
                                        value.span,
                                    ));
                                }
                            }
                        } else {
                            return Err(Diagnostic::error(
                                "mutable slices '&mut [T]' are not supported in v0.2",
                                value.span,
                            ));
                        }
                    } else {
                        let inner_ty = self.check_persistent_borrow(
                            inner,
                            *borrow_mut,
                            value.span,
                            &mut borrows_from,
                        )?;
                        let ref_ty = Type::Ref {
                            is_mut: *borrow_mut,
                            inner: Box::new(inner_ty),
                        };
                        self.record_expr_type(value.span, ref_ty.clone());
                        ref_ty
                    }
                } else {
                    self.check_expr(value, annotated.as_ref())?
                };

                let final_ty = if let Some(expected) = annotated {
                    self.expect_or_coerce(&expected, &val_ty, value.span)?;
                    expected
                } else {
                    if val_ty == Type::Never {
                        return Err(Diagnostic::error(
                            "cannot infer type from diverging expression",
                            value.span,
                        ));
                    }
                    val_ty
                };

                self.register_generic_type(&final_ty);
                self.info.let_types.insert(
                    stmt.span.id,
                    TypedNode {
                        span: stmt.span,
                        ty: final_ty.clone(),
                    },
                );

                let origin = self.borrow_origin(value);
                if let Some((owner, exclusive)) = borrows_from {
                    self.retain_loan(&owner, exclusive);
                } else if matches!(final_ty, Type::Ref { .. } | Type::Slice(_) | Type::Str) {
                    self.retain_view(value)?;
                }
                let has_captures = self.expr_has_captures(value);
                self.insert_var(
                    name.clone(),
                    VarInfo {
                        ty: final_ty,
                        is_mut: *is_mut,
                        id: LocalId::default(),
                        shared_borrows: 0,
                        mut_borrowed: false,
                        origin,
                        has_captures,
                        is_borrowed_binding: false,
                    },
                );
                Ok(())
            }
            StmtKind::Assign { target, op, value } => {
                self.check_assign(target, *op, value, stmt.span)?;
                Ok(())
            }
            StmtKind::Return(expr_opt) => {
                let expected = self.current_return.clone();
                match expr_opt {
                    Some(expr) => {
                        let ty = self.check_expr(expr, Some(&expected))?;
                        self.expect_or_coerce(&expected, &ty, expr.span)?;
                        let origin = self.borrow_origin(expr);
                        if (self.stores_reference(&expected, &mut BTreeSet::new())
                            && !matches!(origin, Origin::Caller(_))
                            && !matches!(&expr.kind, ExprKind::Var(n) if n == "None" && matches!(expected, Type::Option(_))))
                            || (expected == Type::Str
                                && !matches!(origin, Origin::Caller(_) | Origin::Static))
                        {
                            return Err(Diagnostic::error(
                                "cannot return a reference that may borrow a local variable",
                                expr.span,
                            )
                            .with_hint(
                                "return an owned value or a reference derived from a borrowed parameter",
                            ));
                        }
                        if Self::contains_join_handle(&ty) {
                            return Err(Diagnostic::error(
                                "cannot return 'JoinHandle' from a function; join it inside its 'parallel:' block",
                                expr.span,
                            ));
                        }
                        if self.expr_has_captures(expr) {
                            return Err(Diagnostic::error(
                                "cannot return a closure that captures local variables",
                                expr.span,
                            ));
                        }
                    }
                    None => {
                        if expected != Type::Unit {
                            return Err(Diagnostic::error(
                                format!("expected return value of type '{}'", expected),
                                stmt.span,
                            ));
                        }
                    }
                }
                Ok(())
            }
            StmtKind::Break | StmtKind::Continue => {
                if self.loop_depth == 0 {
                    let keyword = if matches!(stmt.kind, StmtKind::Break) {
                        "break"
                    } else {
                        "continue"
                    };
                    return Err(Diagnostic::error(
                        format!("'{}' used outside of a loop", keyword),
                        stmt.span,
                    ));
                }
                Ok(())
            }
            StmtKind::Unsafe { body } => {
                self.unsafe_depth += 1;
                let res = self.check_block(body);
                self.unsafe_depth -= 1;
                res
            }
            StmtKind::Parallel { body } => {
                self.needs_threads = true;
                let par_depth = self.scopes.len();
                self.parallel_scopes.push(par_depth);
                self.parallel_borrows.push(Vec::new());
                let res = self.check_block(body);
                if let Some(borrows) = self.parallel_borrows.pop() {
                    for (vname, is_mut) in borrows {
                        self.release_borrow(&vname, is_mut);
                    }
                }
                self.parallel_scopes.pop();
                res
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (cond, body) in branches {
                    self.check_condition(cond)?;
                    self.check_block(body)?;
                }
                if let Some(body) = else_body {
                    self.check_block(body)?;
                }
                Ok(())
            }
            StmtKind::While { cond, body } => {
                self.check_condition(cond)?;
                self.check_loop_body(body)
            }
            StmtKind::For { var, iter, body } => {
                let mut col_borrow_owner: Option<String> = None;
                let elem_ty = match iter {
                    ForIter::Range { start, end, .. } => {
                        let start_ty = self.check_expr(start, Some(&Type::I64))?;
                        self.expect_type(&Type::I64, &start_ty, start.span)?;
                        let end_ty = self.check_expr(end, Some(&Type::I64))?;
                        self.expect_type(&Type::I64, &end_ty, end.span)?;
                        Type::I64
                    }
                    ForIter::Expr(col) => {
                        let col_ty = self.check_expr_borrow_read(col)?;
                        if let ExprKind::Var(cname) = &col.kind {
                            if let Some(info) = self.lookup_var_mut(cname) {
                                info.shared_borrows += 1;
                                col_borrow_owner = Some(cname.clone());
                            }
                        } else if matches!(col.kind, ExprKind::SelfVal) {
                            if let Some(info) = self.lookup_var_mut("self") {
                                info.shared_borrows += 1;
                                col_borrow_owner = Some("self".to_string());
                            }
                        }
                        let base = match &col_ty {
                            Type::Ref { inner, .. } => inner.as_ref(),
                            other => other,
                        };
                        match base {
                            Type::Vec(elem) | Type::Slice(elem) => {
                                if !elem.is_copy() {
                                    if let Some(owner) = &col_borrow_owner {
                                        self.release_borrow(owner, false);
                                    }
                                    return Err(Diagnostic::error(
                                        format!(
                                            "cannot iterate by value over non-Copy element type '{}'",
                                            elem
                                        ),
                                        col.span,
                                    ));
                                }
                                (**elem).clone()
                            }
                            other => {
                                if let Some(owner) = &col_borrow_owner {
                                    self.release_borrow(owner, false);
                                }
                                return Err(Diagnostic::error(
                                    format!("cannot iterate over type '{}'", other),
                                    col.span,
                                ));
                            }
                        }
                    }
                };

                self.info
                    .loop_elements
                    .insert(stmt.span.id, elem_ty.clone());
                self.push_scope();
                if let Some(owner) = col_borrow_owner {
                    self.retain_loan(&owner, false);
                }
                self.insert_var(
                    var.clone(),
                    VarInfo {
                        ty: elem_ty,
                        is_mut: false,
                        id: LocalId::default(),
                        shared_borrows: 0,
                        mut_borrowed: false,
                        origin: Origin::Unknown,
                        has_captures: false,
                        is_borrowed_binding: false,
                    },
                );
                let res = self.check_loop_body(body);
                self.pop_scope();
                res?;
                Ok(())
            }
            StmtKind::Match { scrutinee, arms } => {
                if arms.is_empty() {
                    return Err(Diagnostic::error(
                        "match statement must have at least one 'case' arm",
                        stmt.span,
                    ));
                }
                self.moves.site = Some(scrutinee.span.id);
                let scrut_ty = self.check_expr_borrow_read(scrutinee)?;
                let exhaustive = self.is_match_exhaustive(&scrut_ty, arms);
                if exhaustive {
                    self.info.exhaustive_matches.insert(stmt.span.id);
                }
                for arm in arms {
                    self.push_scope();
                    self.bind_pattern(&arm.pattern, &scrut_ty, arm.span)?;
                    self.check_block(&arm.body)?;
                    self.pop_scope();
                }
                Ok(())
            }
            StmtKind::Expr(expr) => {
                self.check_expr(expr, None)?;
                Ok(())
            }
        }
    }

    pub(super) fn bind_pattern(
        &mut self,
        pattern: &Pattern,
        scrut_ty: &Type,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let base_ty = match scrut_ty {
            Type::Ref { inner, .. } => inner.as_ref(),
            other => other,
        };
        match pattern {
            Pattern::Wildcard => Ok(()),
            Pattern::Int(_) => {
                if !base_ty.is_integer() {
                    return Err(Diagnostic::error(
                        format!("cannot match integer pattern against '{}'", base_ty),
                        span,
                    ));
                }
                Ok(())
            }
            Pattern::Bool(_) => {
                if *base_ty != Type::Bool {
                    return Err(Diagnostic::error(
                        format!("cannot match bool pattern against '{}'", base_ty),
                        span,
                    ));
                }
                Ok(())
            }
            Pattern::Str(_) => {
                if *base_ty != Type::Str && *base_ty != Type::OwnedString {
                    return Err(Diagnostic::error(
                        format!("cannot match string pattern against '{}'", base_ty),
                        span,
                    ));
                }
                Ok(())
            }
            Pattern::Ident(name) => {
                if name == "None" {
                    if !matches!(base_ty, Type::Option(_)) {
                        return Err(Diagnostic::error(
                            format!("'None' pattern requires Option[...], found '{}'", base_ty),
                            span,
                        ));
                    }
                    return Ok(());
                }
                if let Type::Enum(ename) = base_ty {
                    if let Some(einfo) = self.enums.get(ename) {
                        if let Some(v) = einfo.variants.iter().find(|v| &v.name == name) {
                            if !v.fields.is_empty() {
                                return Err(Diagnostic::error(
                                    format!(
                                        "variant '{}' expects {} field(s) in pattern",
                                        name,
                                        v.fields.len()
                                    ),
                                    span,
                                ));
                            }
                            return Ok(());
                        }
                    }
                }
                let is_borrowed_binding = !base_ty.is_copy();
                self.insert_var(
                    name.clone(),
                    VarInfo {
                        ty: base_ty.clone(),
                        is_mut: false,
                        id: LocalId::default(),
                        shared_borrows: 0,
                        mut_borrowed: false,
                        origin: Origin::Unknown,
                        has_captures: false,
                        is_borrowed_binding,
                    },
                );
                Ok(())
            }
            Pattern::Variant { name, bindings } => match (name.as_str(), base_ty) {
                ("Some", Type::Option(inner)) => {
                    if bindings.len() != 1 {
                        return Err(Diagnostic::error(
                            "Some(...) pattern expects 1 binding",
                            span,
                        ));
                    }
                    self.insert_binding(&bindings[0], (**inner).clone());
                    Ok(())
                }
                ("Ok", Type::Result(ok, _)) => {
                    if bindings.len() != 1 {
                        return Err(Diagnostic::error("Ok(...) pattern expects 1 binding", span));
                    }
                    self.insert_binding(&bindings[0], (**ok).clone());
                    Ok(())
                }
                ("Err", Type::Result(_, err)) => {
                    if bindings.len() != 1 {
                        return Err(Diagnostic::error(
                            "Err(...) pattern expects 1 binding",
                            span,
                        ));
                    }
                    self.insert_binding(&bindings[0], (**err).clone());
                    Ok(())
                }
                (_, Type::Enum(ename)) => {
                    let einfo = self.enums.get(ename).cloned().ok_or_else(|| {
                        Diagnostic::error(format!("unknown enum '{}'", ename), span)
                    })?;
                    let variant =
                        einfo
                            .variants
                            .iter()
                            .find(|v| &v.name == name)
                            .ok_or_else(|| {
                                Diagnostic::error(
                                    format!("enum '{}' has no variant '{}'", ename, name),
                                    span,
                                )
                            })?;
                    if bindings.len() != variant.fields.len() {
                        return Err(Diagnostic::error(
                            format!(
                                "variant '{}' has {} field(s), but pattern binds {}",
                                name,
                                variant.fields.len(),
                                bindings.len()
                            ),
                            span,
                        ));
                    }
                    for (b, fty) in bindings.iter().zip(variant.fields.iter()) {
                        self.insert_binding(b, fty.clone());
                    }
                    Ok(())
                }
                _ => Err(Diagnostic::error(
                    format!(
                        "variant pattern '{}(...)' does not match '{}'",
                        name, base_ty
                    ),
                    span,
                )),
            },
        }
    }

    pub(super) fn insert_binding(&mut self, name: &str, ty: Type) {
        if name == "_" {
            return;
        }
        let is_borrowed_binding = !ty.is_copy();
        self.insert_var(
            name.to_string(),
            VarInfo {
                ty,
                is_mut: false,
                id: LocalId::default(),
                shared_borrows: 0,
                mut_borrowed: false,
                origin: Origin::Unknown,
                has_captures: false,
                is_borrowed_binding,
            },
        );
    }

    pub(super) fn check_assign(
        &mut self,
        target: &AssignTarget,
        op: AssignOp,
        value: &Expr,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let target_ty = match target {
            AssignTarget::Var(name) => {
                let (info, depth) = self.lookup_var_with_depth(name).ok_or_else(|| {
                    Diagnostic::error(format!("cannot find variable '{}' in scope", name), span)
                })?;
                let info = info.clone();
                if let Some(&par_depth) = self.parallel_scopes.last() {
                    if Self::contains_join_handle(&info.ty) && depth <= par_depth {
                        return Err(Diagnostic::error(
                            format!(
                                "cannot assign 'JoinHandle' to variable '{}' declared outside 'parallel:'",
                                name
                            ),
                            span,
                        ));
                    }
                }
                if !info.is_mut {
                    return Err(Diagnostic::error(
                        format!("cannot assign to immutable variable '{}'", name),
                        span,
                    )
                    .with_hint(format!("declare it with 'let mut {}'", name)));
                }
                if info.shared_borrows > 0 || info.mut_borrowed {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot assign to '{}' because it is currently borrowed",
                            name
                        ),
                        span,
                    ));
                }
                if op != AssignOp::Assign {
                    self.ensure_usable(name, span)?;
                }
                info.ty
            }
            AssignTarget::Deref(name) => {
                self.ensure_usable(name, span)?;
                let info = self.lookup_var(name).cloned().ok_or_else(|| {
                    Diagnostic::error(format!("cannot find reference '{}'", name), span)
                })?;
                match info.ty {
                    Type::Ref {
                        is_mut: true,
                        inner,
                    } => (*inner).clone(),
                    Type::Ref { is_mut: false, .. } => {
                        return Err(Diagnostic::error(
                            format!("cannot assign through immutable reference '&' '{}'", name),
                            span,
                        ));
                    }
                    Type::Box(inner) => {
                        if !info.is_mut {
                            return Err(Diagnostic::error(
                                format!("cannot mutate immutable Box '{}'", name),
                                span,
                            ));
                        }
                        (*inner).clone()
                    }
                    Type::RawPtr {
                        is_mut: true,
                        inner,
                    } => {
                        if self.unsafe_depth == 0 {
                            return Err(Diagnostic::error(
                                "dereferencing raw pointer '*mut' requires an 'unsafe:' block",
                                span,
                            ));
                        }
                        (*inner).clone()
                    }
                    Type::RawPtr { is_mut: false, .. } => {
                        return Err(Diagnostic::error(
                            format!("cannot assign through const raw pointer '*{}'", name),
                            span,
                        ));
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot dereference non-reference type '{}'", other),
                            span,
                        ));
                    }
                }
            }
            AssignTarget::Field { object, field } => {
                let obj_ty = self.check_expr_borrow_read(object)?;
                let base_ty = peel_ref_or_box(&obj_ty);
                let field_ty = match base_ty {
                    Type::Struct(sname) => self
                        .structs
                        .get(sname)
                        .and_then(|s| s.fields.iter().find(|(n, _)| n == field))
                        .map(|(_, t)| t.clone())
                        .ok_or_else(|| {
                            Diagnostic::error(
                                format!("struct '{}' has no field '{}'", sname, field),
                                span,
                            )
                        })?,
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot access field '{}' on type '{}'", field, other),
                            span,
                        ));
                    }
                };
                self.ensure_mut_receiver(object, &format!("field '{}'", field), span)?;
                field_ty
            }
            AssignTarget::Index { target, index } => {
                let idx_ty = self.check_expr(index, Some(&Type::I64))?;
                if !idx_ty.is_integer() {
                    return Err(Diagnostic::error(
                        format!("index must be an integer, found '{}'", idx_ty),
                        index.span,
                    ));
                }
                if let ExprKind::Var(name) = &target.kind {
                    let info = self.lookup_var(name).cloned().ok_or_else(|| {
                        Diagnostic::error(format!("cannot find variable '{}'", name), target.span)
                    })?;
                    self.ensure_usable(name, target.span)?;
                    match &info.ty {
                        Type::Ref { is_mut: true, .. } => {}
                        Type::Ref { is_mut: false, .. } => {
                            return Err(Diagnostic::error(
                                "cannot mutate Vec through immutable reference",
                                span,
                            ));
                        }
                        Type::Slice(_) => {
                            return Err(Diagnostic::error(
                                "cannot mutate elements of immutable slice '&[T]'",
                                span,
                            ));
                        }
                        _ => {
                            if !info.is_mut {
                                return Err(Diagnostic::error(
                                    format!("cannot mutate immutable Vec '{}'", name),
                                    span,
                                ));
                            }
                        }
                    }
                }
                let t_ty = self.check_expr_borrow_read(target)?;
                if !matches!(target.kind, ExprKind::Var(_)) {
                    self.ensure_mut_receiver(target, "Vec", span)?;
                }
                match peel_ref(&t_ty) {
                    Type::Vec(elem) => (**elem).clone(),
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot index-assign into type '{}'", other),
                            target.span,
                        ));
                    }
                }
            }
        };

        let val_ty = self.check_expr(value, Some(&target_ty))?;
        self.expect_or_coerce(&target_ty, &val_ty, value.span)?;
        if self.expr_has_captures(value) {
            return Err(Diagnostic::error(
                "cannot assign a capturing closure to storage that may outlive its environment",
                value.span,
            ));
        }
        if self.stores_reference(&target_ty, &mut BTreeSet::new())
            || (target_ty == Type::Str && !matches!(value.kind, ExprKind::Str(_)))
        {
            // A replacement loan would have to remain live in the destination
            // scope on every path. Only rebinding to the same origin is proven.
            let origin = self.borrow_origin(value);
            let same = matches!(target, AssignTarget::Var(name) if self.lookup_var(name)
                .is_some_and(|v| v.origin == origin && matches!(origin,Origin::Caller(_)|Origin::Static)));
            if !same {
                return Err(Diagnostic::error(
                    "cannot assign a reference with a different or unknown lifetime",
                    value.span,
                )
                .with_hint("introduce a new binding with let inside the borrow's scope"));
            }
        }
        if op != AssignOp::Assign && !target_ty.is_numeric() {
            return Err(Diagnostic::error(
                format!(
                    "compound assignment requires numeric type, found '{}'",
                    target_ty
                ),
                span,
            ));
        }

        if let AssignTarget::Var(name) = target {
            if op == AssignOp::Assign {
                if let Some(info) = self.lookup_var_mut(name) {
                    info.has_captures = false;
                    let id = info.id;
                    self.moves.initialize(id);
                }
            }
        }
        Ok(())
    }

    fn check_condition(&mut self, cond: &Expr) -> Result<(), Diagnostic> {
        self.moves.site = Some(cond.span.id);
        let ty = self.check_expr(cond, Some(&Type::Bool))?;
        self.expect_type(&Type::Bool, &ty, cond.span)
    }

    fn check_loop_body(&mut self, body: &[Stmt]) -> Result<(), Diagnostic> {
        self.loop_depth += 1;
        let result = self.check_block(body);
        self.loop_depth -= 1;
        result
    }

    pub(super) fn is_match_exhaustive(&self, scrut_ty: &Type, arms: &[MatchArm]) -> bool {
        let base_ty = match scrut_ty {
            Type::Ref { inner, .. } => inner.as_ref(),
            other => other,
        };
        let mut seen_variants = BTreeSet::new();
        let mut seen_bools = (false, false);

        for arm in arms {
            match &arm.pattern {
                Pattern::Wildcard => return true,
                Pattern::Bool(b) => {
                    if *b {
                        seen_bools.1 = true;
                    } else {
                        seen_bools.0 = true;
                    }
                }
                Pattern::Ident(name) => {
                    if name == "None" && matches!(base_ty, Type::Option(_)) {
                        seen_variants.insert("None".to_string());
                    } else if let Type::Enum(ename) = base_ty {
                        if self
                            .enums
                            .get(ename)
                            .map_or(false, |e| e.variants.iter().any(|v| &v.name == name))
                        {
                            seen_variants.insert(name.clone());
                        } else {
                            return true;
                        }
                    } else {
                        return true;
                    }
                }
                Pattern::Variant { name, .. } => {
                    seen_variants.insert(name.clone());
                }
                Pattern::Int(_) | Pattern::Str(_) => {}
            }
        }

        match base_ty {
            Type::Bool => seen_bools.0 && seen_bools.1,
            Type::Option(_) => seen_variants.contains("Some") && seen_variants.contains("None"),
            Type::Result(_, _) => seen_variants.contains("Ok") && seen_variants.contains("Err"),
            Type::Enum(ename) => self.enums.get(ename).map_or(false, |e| {
                !e.variants.is_empty() && e.variants.iter().all(|v| seen_variants.contains(&v.name))
            }),
            _ => false,
        }
    }
}
