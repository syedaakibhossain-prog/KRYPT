use std::collections::BTreeMap;

use crate::span::{Diagnostic, Span};
use crate::types::Type;

use super::*;

impl Checker {
    pub(super) fn check_expr_borrow_read(&mut self, expr: &Expr) -> Result<Type, Diagnostic> {
        match &expr.kind {
            ExprKind::Var(name) => {
                self.ensure_usable(name, expr.span)?;
                let (ty, depth, mut_borrowed) = {
                    let (info, d) = self.lookup_var_with_depth(name).ok_or_else(|| {
                        Diagnostic::error(format!("cannot find variable '{}'", name), expr.span)
                    })?;
                    (info.ty.clone(), d, info.mut_borrowed)
                };
                if mut_borrowed {
                    return Err(Diagnostic::error(
                        format!("cannot read '{}' while it is mutably borrowed", name),
                        expr.span,
                    ));
                }
                self.record_spawn_capture(
                    name,
                    &ty,
                    depth,
                    SpawnCaptureKind::SharedRef,
                    expr.span,
                )?;
                self.record_capture_if_outer(name, &ty, depth, expr.span)?;
                self.record_expr_type(expr.span, ty.clone());
                Ok(ty)
            }
            ExprKind::SelfVal => {
                self.ensure_usable("self", expr.span)?;
                let info = self.lookup_var("self").ok_or_else(|| {
                    Diagnostic::error("'self' used outside of a method", expr.span)
                })?;
                let ty = info.ty.clone();
                self.record_expr_type(expr.span, ty.clone());
                Ok(ty)
            }
            ExprKind::Field { object, field } => {
                self.check_field_access(object, field, expr.span, true)
            }
            ExprKind::Deref(inner) => {
                let inner_ty = self.check_expr_borrow_read(inner)?;
                let pointee = match inner_ty {
                    Type::Ref { inner: p, .. } | Type::Box(p) => *p,
                    Type::RawPtr { inner: p, .. } => {
                        if self.unsafe_depth == 0 {
                            return Err(Diagnostic::error(
                                "dereference of raw pointer requires an 'unsafe:' block",
                                expr.span,
                            ));
                        }
                        *p
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot dereference non-pointer type '{}'", other),
                            expr.span,
                        ));
                    }
                };
                self.register_generic_type(&pointee);
                self.record_expr_type(expr.span, pointee.clone());
                Ok(pointee)
            }
            _ => self.check_expr(expr, None),
        }
    }

    pub(super) fn check_expr(
        &mut self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        let ty = match &expr.kind {
            ExprKind::Int(_) => match expected {
                Some(exp) if exp.is_integer() => exp.clone(),
                _ => Type::I64,
            },
            ExprKind::Float(_) => {
                if matches!(expected, Some(Type::F32)) {
                    Type::F32
                } else {
                    Type::F64
                }
            }
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::Str(_) => Type::Str,
            ExprKind::Unit => Type::Unit,
            ExprKind::SelfVal => self.consume_var("self", expr.span)?,
            ExprKind::VecLit(elements) => {
                let elem_exp = match expected {
                    Some(Type::Vec(e)) => Some(e.as_ref()),
                    _ => None,
                };
                if elements.is_empty() {
                    let elem_ty = elem_exp.cloned().ok_or_else(|| {
                        Diagnostic::error(
                            "cannot infer type of empty Vec '[]'; add annotation like ': Vec[i64]'",
                            expr.span,
                        )
                    })?;
                    let vty = Type::Vec(Box::new(elem_ty));
                    self.register_generic_type(&vty);
                    vty
                } else {
                    let first_ty = self.check_expr(&elements[0], elem_exp)?;
                    let elem_ty = if let Some(exp) = elem_exp {
                        if Self::is_dyn_ref_type(exp) {
                            self.expect_or_coerce(exp, &first_ty, elements[0].span)?;
                            exp.clone()
                        } else {
                            first_ty
                        }
                    } else {
                        first_ty
                    };
                    for el in &elements[1..] {
                        let ety = self.check_expr(el, Some(&elem_ty))?;
                        self.expect_or_coerce(&elem_ty, &ety, el.span)?;
                    }
                    let vty = Type::Vec(Box::new(elem_ty));
                    self.register_generic_type(&vty);
                    vty
                }
            }
            ExprKind::Var(name) => {
                if name == "None" {
                    match expected {
                        Some(Type::Option(inner)) => {
                            let opt = Type::Option(inner.clone());
                            self.register_generic_type(&opt);
                            opt
                        }
                        _ => {
                            return Err(Diagnostic::error(
                                "cannot infer type of 'None'; add a type annotation like ': Option[i64]'",
                                expr.span,
                            ));
                        }
                    }
                } else if let Some(ename) = self.variant_to_enum.get(name).cloned() {
                    if let Some(einfo) = self.enums.get(&ename) {
                        let v =
                            einfo
                                .variants
                                .iter()
                                .find(|v| &v.name == name)
                                .ok_or_else(|| {
                                    Diagnostic::error(
                                        format!("enum '{}' has no variant '{}'", ename, name),
                                        expr.span,
                                    )
                                })?;
                        if !v.fields.is_empty() {
                            return Err(Diagnostic::error(
                                format!(
                                    "variant '{}' requires {} argument(s)",
                                    name,
                                    v.fields.len()
                                ),
                                expr.span,
                            ));
                        }
                        Type::Enum(ename)
                    } else if let Some(edef) = self.generic_enums.get(&ename).cloned() {
                        if let Some(Type::Enum(concrete_ename)) = expected {
                            self.info
                                .enum_variant_types
                                .insert(expr.span.id, concrete_ename.clone());
                            Type::Enum(concrete_ename.clone())
                        } else {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot infer generic arguments for enum '{}::{}'; annotate the type",
                                    edef.name, name
                                ),
                                expr.span,
                            ));
                        }
                    } else {
                        return Err(Diagnostic::error(
                            format!("unknown enum '{}'", ename),
                            expr.span,
                        ));
                    }
                } else if self.lookup_var(name).is_none() {
                    if let Some(sig) = self.fns.get(name).cloned() {
                        if sig.is_unsafe || sig.is_extern {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot use unsafe/extern function '{}' as a safe fn value",
                                    name
                                ),
                                expr.span,
                            ));
                        }
                        let fty = Type::Fn {
                            params: sig.params.iter().map(|(_, t)| t.clone()).collect(),
                            ret: Box::new(sig.return_type.clone()),
                        };
                        self.register_generic_type(&fty);
                        self.fn_wrappers.insert(name.clone(), fty.clone());
                        self.info.fn_value_refs.insert(expr.span.id, name.clone());
                        fty
                    } else {
                        self.consume_var(name, expr.span)?
                    }
                } else {
                    self.consume_var(name, expr.span)?
                }
            }
            ExprKind::TypeApp { .. } => {
                return Err(Diagnostic::error(
                    "type application must be followed by '(...)' or '.method(...)'",
                    expr.span,
                ));
            }
            ExprKind::Unary { op, expr: inner } => {
                let inner_ty = self.check_expr(inner, expected)?;
                match op {
                    UnaryOp::Neg => {
                        if !inner_ty.is_numeric() {
                            return Err(Diagnostic::error(
                                format!("cannot negate type '{}'", inner_ty),
                                expr.span,
                            ));
                        }
                        inner_ty
                    }
                    UnaryOp::Not => {
                        self.expect_type(&Type::Bool, &inner_ty, inner.span)?;
                        Type::Bool
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                let (lty, rty) = if matches!(op, BinaryOp::Eq | BinaryOp::NotEq) {
                    let lty = self.check_expr_borrow_read(left)?;
                    let rty = if matches!(
                        right.kind,
                        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Closure { .. }
                    ) || matches!(&right.kind, ExprKind::Var(n) if n == "None")
                    {
                        self.check_expr(right, Some(&lty))?
                    } else {
                        self.check_expr_borrow_read(right)?
                    };
                    (lty, rty)
                } else {
                    let lty = self.check_expr(left, None)?;
                    let rty = self.check_expr(right, Some(&lty))?;
                    (lty, rty)
                };
                let mixed_str_eq = matches!(op, BinaryOp::Eq | BinaryOp::NotEq)
                    && matches!(peel_ref(&lty), Type::Str | Type::OwnedString)
                    && matches!(peel_ref(&rty), Type::Str | Type::OwnedString);
                if !mixed_str_eq {
                    self.expect_type(&lty, &rty, right.span)?;
                }
                match op {
                    BinaryOp::Add
                    | BinaryOp::Sub
                    | BinaryOp::Mul
                    | BinaryOp::Div
                    | BinaryOp::Rem => {
                        if !lty.is_numeric() {
                            return Err(Diagnostic::error(
                                format!(
                                    "arithmetic operator requires numeric types, found '{}'",
                                    lty
                                ),
                                expr.span,
                            ));
                        }
                        if *op == BinaryOp::Rem && !lty.is_integer() {
                            return Err(Diagnostic::error(
                                "remainder '%' requires integer operands",
                                expr.span,
                            ));
                        }
                        lty
                    }
                    BinaryOp::Eq | BinaryOp::NotEq => {
                        let base_l = peel_ref(&lty);
                        let is_unit_enum = matches!(
                            base_l,
                            Type::Enum(ename)
                                if self.enums.get(ename).map_or(false, |e| e.variants.iter().all(|v| v.fields.is_empty()))
                        );
                        let comparable = mixed_str_eq
                            || lty.is_numeric()
                            || is_unit_enum
                            || matches!(
                                lty,
                                Type::Bool | Type::Str | Type::OwnedString | Type::RawPtr { .. }
                            );
                        if !comparable {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot compare values of type '{}' with '==' or '!='",
                                    lty
                                ),
                                expr.span,
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq => {
                        if !lty.is_numeric() {
                            return Err(Diagnostic::error(
                                format!(
                                    "comparison operator requires numeric types, found '{}'",
                                    lty
                                ),
                                expr.span,
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        self.expect_type(&Type::Bool, &lty, left.span)?;
                        Type::Bool
                    }
                }
            }
            ExprKind::Borrow {
                is_mut,
                expr: inner,
            } => {
                if let Some(Type::Slice(elem)) = expected {
                    if !*is_mut {
                        let inner_ty = self.check_expr_borrow_read(inner)?;
                        if let Type::Vec(velem) = inner_ty {
                            if &velem == elem {
                                let sl = Type::Slice(elem.clone());
                                self.register_generic_type(&sl);
                                self.record_expr_type(expr.span, sl.clone());
                                return Ok(sl);
                            }
                            return Err(Diagnostic::error(
                                format!("cannot borrow 'Vec[{}]' as slice '&[{}]'", velem, elem),
                                expr.span,
                            ));
                        }
                        return Err(Diagnostic::error(
                            format!("cannot borrow '{}' as slice '&[{}]'", inner_ty, elem),
                            expr.span,
                        ));
                    }
                }
                let inner_ty = match &inner.kind {
                    ExprKind::Var(name) => {
                        self.check_temp_borrow(name, *is_mut, expr.span, inner.span)?
                    }
                    ExprKind::SelfVal => {
                        self.check_temp_borrow("self", *is_mut, expr.span, inner.span)?
                    }
                    ExprKind::Field { .. } | ExprKind::Deref(_) => {
                        let ty = self.check_expr_borrow_read(inner)?;
                        if *is_mut {
                            self.ensure_mut_receiver(inner, &ty.to_string(), expr.span)?;
                            self.upgrade_spawn_field_mut_borrow(inner, expr.span)?;
                        }
                        ty
                    }
                    _ => self.check_expr(inner, None)?,
                };
                Type::Ref {
                    is_mut: *is_mut,
                    inner: Box::new(inner_ty),
                }
            }
            ExprKind::Deref(inner) => {
                let inner_ty = self.check_expr_borrow_read(inner)?;
                match inner_ty {
                    Type::Ref { inner: pointee, .. } => {
                        if !pointee.is_copy() {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot move non-Copy type '{}' out of a reference",
                                    pointee
                                ),
                                expr.span,
                            ));
                        }
                        *pointee
                    }
                    Type::Box(pointee) => {
                        if !pointee.is_copy() {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot move non-Copy type '{}' out of Box via '*'; use '.into_inner()'",
                                    pointee
                                ),
                                expr.span,
                            ));
                        }
                        *pointee
                    }
                    Type::RawPtr { inner: pointee, .. } => {
                        if self.unsafe_depth == 0 {
                            return Err(Diagnostic::error(
                                "dereference of raw pointer requires an 'unsafe:' block",
                                expr.span,
                            ));
                        }
                        if !pointee.is_copy() {
                            return Err(Diagnostic::error(
                                format!("cannot copy non-Copy type '{}' via raw pointer", pointee),
                                expr.span,
                            ));
                        }
                        *pointee
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot dereference non-pointer type '{}'", other),
                            expr.span,
                        ));
                    }
                }
            }
            ExprKind::Try(inner) => {
                let inner_ty = self.check_expr(inner, None)?;
                self.register_generic_type(&inner_ty);
                match inner_ty {
                    Type::Result(ok, err) => match &self.current_return {
                        Type::Result(_, ret_err) => {
                            if &err != ret_err {
                                return Err(Diagnostic::error(
                                    format!(
                                        "incompatible error type in '?': function returns '{}', expression has '{}'",
                                        ret_err, err
                                    ),
                                    expr.span,
                                ));
                            }
                            (*ok).clone()
                        }
                        other => {
                            return Err(Diagnostic::error(
                                format!(
                                    "the '?' operator on Result can only be used in a function returning Result, found '{}'",
                                    other
                                ),
                                expr.span,
                            ));
                        }
                    },
                    Type::Option(val_ty) => match &self.current_return {
                        Type::Option(_) => (*val_ty).clone(),
                        other => {
                            return Err(Diagnostic::error(
                                format!(
                                    "the '?' operator on Option can only be used in a function returning Option, found '{}'",
                                    other
                                ),
                                expr.span,
                            ));
                        }
                    },
                    other => {
                        return Err(Diagnostic::error(
                            format!(
                                "the '?' operator requires 'Result[T, E]' or 'Option[T]', found '{}'",
                                other
                            ),
                            expr.span,
                        ));
                    }
                }
            }
            ExprKind::Index { target, index } => {
                let target_ty = self.check_expr_borrow_read(target)?;
                let idx_ty = self.check_expr(index, Some(&Type::I64))?;
                if !idx_ty.is_integer() {
                    return Err(Diagnostic::error(
                        format!("index must be an integer, found '{}'", idx_ty),
                        index.span,
                    ));
                }
                match peel_ref(&target_ty) {
                    Type::Vec(elem) | Type::Slice(elem) => {
                        if !elem.is_copy() {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot index-move non-Copy element type '{}'; use '.get(...)' or borrow",
                                    elem
                                ),
                                expr.span,
                            ));
                        }
                        (**elem).clone()
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot index into type '{}'", other),
                            expr.span,
                        ));
                    }
                }
            }
            ExprKind::Cast { expr: inner, ty } => {
                let from_ty = self.check_expr(inner, None)?;
                let to_ty = self.resolve_type(ty)?;
                let valid = ((from_ty.is_numeric() || from_ty == Type::Bool) && to_ty.is_numeric())
                    || (matches!(from_ty, Type::Ref { .. })
                        && matches!(to_ty, Type::RawPtr { .. }))
                    || (matches!(from_ty, Type::RawPtr { .. })
                        && matches!(
                            to_ty,
                            Type::RawPtr { .. } | Type::Usize | Type::U64 | Type::Isize
                        ))
                    || (from_ty.is_integer() && matches!(to_ty, Type::RawPtr { .. }));
                if !valid {
                    return Err(Diagnostic::error(
                        format!("cannot cast '{}' as '{}'", from_ty, to_ty),
                        expr.span,
                    ));
                }
                to_ty
            }
            ExprKind::Closure { params, ret, body } => {
                self.check_closure(params, ret.as_ref(), body, expected, None, expr.span)?
            }
            ExprKind::Spawn(inner) => self.check_spawn_expr(inner, expr.span)?,
            ExprKind::StructInit {
                name,
                type_args,
                fields,
            } => {
                let sname = if self.generic_structs.contains_key(name) {
                    let def = self.generic_structs.get(name).unwrap().clone();
                    if !type_args.is_empty() {
                        let mut concrete = Vec::new();
                        for ta in type_args {
                            concrete.push(self.resolve_type(ta)?);
                        }
                        let ty = self.instantiate_generic_struct(&def, &concrete, expr.span)?;
                        match ty {
                            Type::Struct(s) => s,
                            _ => unreachable!(),
                        }
                    } else if let Some(Type::Struct(expected_name)) = expected {
                        if expected_name.starts_with(&format!("{}__", name)) {
                            expected_name.clone()
                        } else {
                            let mut inferred_map: BTreeMap<String, Type> = BTreeMap::new();
                            for (fname, fexpr) in fields {
                                if let Some(fdef) = def.fields.iter().find(|f| &f.name == fname) {
                                    let actual_ty = self.check_expr_borrow_read(fexpr)?;
                                    unify_type_expr(&fdef.ty, &actual_ty, &mut inferred_map);
                                }
                            }
                            let mut concrete = Vec::new();
                            for gp in &def.generics {
                                let ct = inferred_map.get(&gp.name).cloned().ok_or_else(|| {
                                    Diagnostic::error(
                                        format!(
                                            "cannot infer generic parameter '{}' for '{}'; specify {}[...]",
                                            gp.name, name, name
                                        ),
                                        expr.span,
                                    )
                                })?;
                                concrete.push(ct);
                            }
                            let ty = self.instantiate_generic_struct(&def, &concrete, expr.span)?;
                            match ty {
                                Type::Struct(s) => s,
                                _ => unreachable!(),
                            }
                        }
                    } else {
                        // Infer generic args from field expressions!
                        let mut inferred_map: BTreeMap<String, Type> = BTreeMap::new();
                        for (fname, fexpr) in fields {
                            if let Some(fdef) = def.fields.iter().find(|f| &f.name == fname) {
                                let actual_ty = self.check_expr_borrow_read(fexpr)?;
                                unify_type_expr(&fdef.ty, &actual_ty, &mut inferred_map);
                            }
                        }
                        let mut concrete = Vec::new();
                        for gp in &def.generics {
                            let ct = inferred_map.get(&gp.name).cloned().ok_or_else(|| {
                                Diagnostic::error(
                                    format!(
                                        "cannot infer generic parameter '{}' for '{}'; specify {}[...]",
                                        gp.name, name, name
                                    ),
                                    expr.span,
                                )
                            })?;
                            concrete.push(ct);
                        }
                        let ty = self.instantiate_generic_struct(&def, &concrete, expr.span)?;
                        match ty {
                            Type::Struct(s) => s,
                            _ => unreachable!(),
                        }
                    }
                } else {
                    name.clone()
                };

                self.info
                    .struct_init_names
                    .insert(expr.span.id, sname.clone());

                let sinfo = self.structs.get(&sname).cloned().ok_or_else(|| {
                    Diagnostic::error(format!("unknown struct '{}'", sname), expr.span)
                })?;
                if fields.len() != sinfo.fields.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "struct '{}' expects {} field(s), got {}",
                            sname,
                            sinfo.fields.len(),
                            fields.len()
                        ),
                        expr.span,
                    ));
                }
                let mut seen = BTreeSet::new();
                for (fname, fexpr) in fields {
                    if !seen.insert(fname.clone()) {
                        return Err(Diagnostic::error(
                            format!("duplicate field '{}' in struct '{}'", fname, sname),
                            fexpr.span,
                        ));
                    }
                    let expected_fty = sinfo
                        .fields
                        .iter()
                        .find(|(n, _)| n == fname)
                        .map(|(_, t)| t.clone())
                        .ok_or_else(|| {
                            Diagnostic::error(
                                format!("struct '{}' has no field '{}'", sname, fname),
                                fexpr.span,
                            )
                        })?;
                    let actual_fty = self.check_expr(fexpr, Some(&expected_fty))?;
                    self.expect_or_coerce(&expected_fty, &actual_fty, fexpr.span)?;
                }
                Type::Struct(sname)
            }
            ExprKind::Field { object, field } => {
                return self.check_field_access(object, field, expr.span, false);
            }
            ExprKind::Call { callee, args } => {
                let result = self.check_call(callee, args, expected, expr.span)?;
                self.check_argument_loans(args)?;
                result
            }
            ExprKind::MethodCall {
                receiver,
                method,
                args,
            } => {
                let result = self.check_method_call(receiver, method, args, expected, expr.span)?;
                self.check_argument_loans(args)?;
                result
            }
        };

        self.register_generic_type(&ty);
        self.record_expr_type(expr.span, ty.clone());
        Ok(ty)
    }

    pub(super) fn check_temp_borrow(
        &mut self,
        name: &str,
        is_mut: bool,
        borrow_span: Span,
        inner_span: Span,
    ) -> Result<Type, Diagnostic> {
        self.ensure_usable(name, borrow_span)?;
        let (info, depth) = {
            let (i, d) = self.lookup_var_with_depth(name).ok_or_else(|| {
                Diagnostic::error(format!("cannot find variable '{}'", name), borrow_span)
            })?;
            (i.clone(), d)
        };
        if is_mut {
            if !info.is_mut && !matches!(info.ty, Type::Ref { is_mut: true, .. }) {
                return Err(Diagnostic::error(
                    format!("cannot borrow immutable variable '{}' as mutable", name),
                    borrow_span,
                ));
            }
            if info.mut_borrowed || info.shared_borrows > 0 {
                return Err(Diagnostic::error(
                    format!(
                        "cannot borrow '{}' as mutable because it is already borrowed",
                        name
                    ),
                    borrow_span,
                ));
            }
        } else if info.mut_borrowed {
            return Err(Diagnostic::error(
                format!(
                    "cannot borrow '{}' as immutable because it is mutably borrowed",
                    name
                ),
                borrow_span,
            ));
        }
        let kind = if is_mut {
            SpawnCaptureKind::MutRef
        } else {
            SpawnCaptureKind::SharedRef
        };
        self.record_capture_if_outer(name, &info.ty, depth, borrow_span)?;
        self.record_spawn_capture(name, &info.ty, depth, kind, borrow_span)?;
        self.record_expr_type(inner_span, info.ty.clone());
        Ok(info.ty)
    }

    pub(super) fn check_field_access(
        &mut self,
        object: &Expr,
        field: &str,
        expr_span: Span,
        allow_non_copy: bool,
    ) -> Result<Type, Diagnostic> {
        if let ExprKind::Var(ename) = &object.kind {
            if let Some(einfo) = self.enums.get(ename) {
                let v = einfo
                    .variants
                    .iter()
                    .find(|v| &v.name == field)
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!("enum '{}' has no variant '{}'", ename, field),
                            expr_span,
                        )
                    })?;
                if !v.fields.is_empty() {
                    return Err(Diagnostic::error(
                        format!(
                            "variant '{}.{}' requires {} argument(s)",
                            ename,
                            field,
                            v.fields.len()
                        ),
                        expr_span,
                    ));
                }
                let ty = Type::Enum(ename.clone());
                self.register_generic_type(&ty);
                self.record_expr_type(expr_span, ty.clone());
                self.info
                    .enum_variant_types
                    .insert(expr_span.id, ename.clone());
                return Ok(ty);
            }
        }
        if let ExprKind::TypeApp {
            name: ename,
            type_args,
        } = &object.kind
        {
            if let Some(def) = self.generic_enums.get(ename).cloned() {
                let vdef = def
                    .variants
                    .iter()
                    .find(|v| v.name == field)
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!("enum '{}' has no variant '{}'", ename, field),
                            expr_span,
                        )
                    })?;
                if !vdef.fields.is_empty() {
                    return Err(Diagnostic::error(
                        format!(
                            "variant '{}.{}' requires {} argument(s)",
                            ename,
                            field,
                            vdef.fields.len()
                        ),
                        expr_span,
                    ));
                }
                let mut concrete = Vec::new();
                for ta in type_args {
                    concrete.push(self.resolve_type(ta)?);
                }
                let ety = self.instantiate_generic_enum(&def, &concrete, expr_span)?;
                if let Type::Enum(mangled) = &ety {
                    self.info
                        .enum_variant_types
                        .insert(expr_span.id, mangled.clone());
                }
                self.record_expr_type(expr_span, ety.clone());
                return Ok(ety);
            }
        }

        let obj_ty = self.check_expr_borrow_read(object)?;
        let base_ty = peel_ref_or_box(&obj_ty);
        let fty = match base_ty {
            Type::Struct(sname) => {
                let sinfo = self.structs.get(sname).unwrap();
                let fty = sinfo
                    .fields
                    .iter()
                    .find(|(n, _)| n == field)
                    .map(|(_, t)| t.clone())
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!("struct '{}' has no field '{}'", sname, field),
                            expr_span,
                        )
                    })?;
                if !allow_non_copy && !fty.is_copy() {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot move non-Copy field '{}' out of struct '{}'",
                            field, sname
                        ),
                        expr_span,
                    ));
                }
                fty
            }
            other => {
                return Err(Diagnostic::error(
                    format!("cannot access field '{}' on '{}'", field, other),
                    expr_span,
                ));
            }
        };
        self.register_generic_type(&fty);
        self.record_expr_type(expr_span, fty.clone());
        Ok(fty)
    }
}
