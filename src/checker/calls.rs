use std::collections::BTreeMap;

use crate::span::{Diagnostic, Span};

use super::*;
use crate::types::Type;

impl Checker {
    pub(super) fn check_call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&Type>,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        let call_fn_value = match &callee.kind {
            ExprKind::Var(n) => self.lookup_var(n).is_some(),
            ExprKind::TypeApp { .. } => false,
            _ => true,
        };
        if call_fn_value {
            let callee_ty = self.check_expr(callee, None)?;
            match callee_ty {
                Type::Fn { params, ret } => {
                    if args.len() != params.len() {
                        return Err(Diagnostic::error(
                            format!(
                                "function value expects {} argument(s), got {}",
                                params.len(),
                                args.len()
                            ),
                            span,
                        ));
                    }
                    for (arg, pty) in args.iter().zip(params.iter()) {
                        let aty = self.check_expr(arg, Some(pty))?;
                        self.expect_or_coerce(pty, &aty, arg.span)?;
                    }
                    self.call_targets
                        .insert((span.start, span.end), CallTarget::FnValue);
                    return Ok(*ret);
                }
                other => {
                    return Err(Diagnostic::error(
                        format!("cannot call value of non-function type '{}'", other),
                        callee.span,
                    ));
                }
            }
        }

        let (name, explicit_type_args) = match &callee.kind {
            ExprKind::Var(n) => (n.clone(), Vec::new()),
            ExprKind::TypeApp { name, type_args } => (name.clone(), type_args.clone()),
            _ => unreachable!(),
        };

        // Built-ins
        match name.as_str() {
            "println" | "print" => {
                self.check_format_print_args(&name, args, name == "println", span)?;
                self.call_targets
                    .insert((span.start, span.end), CallTarget::Builtin(name));
                return Ok(Type::Unit);
            }
            "assert" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        "assert(cond, msg) expects 2 arguments",
                        span,
                    ));
                }
                let cty = self.check_expr(&args[0], Some(&Type::Bool))?;
                self.expect_type(&Type::Bool, &cty, args[0].span)?;
                let mty = self.check_expr(&args[1], Some(&Type::Str))?;
                self.expect_type(&Type::Str, &mty, args[1].span)?;
                self.call_targets
                    .insert((span.start, span.end), CallTarget::Builtin(name));
                return Ok(Type::Unit);
            }
            "Some" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error("Some(x) expects 1 argument", span));
                }
                let inner_exp = match expected {
                    Some(Type::Option(t)) => Some(t.as_ref()),
                    _ => None,
                };
                let inner_ty = self.check_expr(&args[0], inner_exp)?;
                let final_inner = if let Some(exp_inner) = inner_exp {
                    if Self::is_dyn_ref_type(exp_inner) {
                        self.expect_or_coerce(exp_inner, &inner_ty, args[0].span)?;
                        exp_inner.clone()
                    } else {
                        inner_ty
                    }
                } else {
                    inner_ty
                };
                let opt = Type::Option(Box::new(final_inner));
                self.register_generic_type(&opt);
                self.call_targets
                    .insert((span.start, span.end), CallTarget::Builtin(name));
                return Ok(opt);
            }
            "Ok" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error("Ok(x) expects 1 argument", span));
                }
                let (ok_exp, err_ty) = match expected {
                    Some(Type::Result(ok, err)) => (Some(ok.as_ref()), (**err).clone()),
                    _ => {
                        return Err(Diagnostic::error(
                            "cannot infer error type for 'Ok(...)'; annotate as Result[T, E]",
                            span,
                        ));
                    }
                };
                let ok_ty = self.check_expr(&args[0], ok_exp)?;
                let exp_ok = ok_exp.unwrap();
                self.expect_or_coerce(exp_ok, &ok_ty, args[0].span)?;
                let final_ok = if Self::is_dyn_ref_type(exp_ok) {
                    exp_ok.clone()
                } else {
                    ok_ty
                };
                let res = Type::Result(Box::new(final_ok), Box::new(err_ty));
                self.register_generic_type(&res);
                self.call_targets
                    .insert((span.start, span.end), CallTarget::Builtin(name));
                return Ok(res);
            }
            "Err" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error("Err(e) expects 1 argument", span));
                }
                let (ok_ty, err_exp) = match expected {
                    Some(Type::Result(ok, err)) => ((**ok).clone(), Some(err.as_ref())),
                    _ => {
                        return Err(Diagnostic::error(
                            "cannot infer Ok type for 'Err(...)'; annotate as Result[T, E]",
                            span,
                        ));
                    }
                };
                let err_ty = self.check_expr(&args[0], err_exp)?;
                let exp_err = err_exp.unwrap();
                self.expect_or_coerce(exp_err, &err_ty, args[0].span)?;
                let final_err = if Self::is_dyn_ref_type(exp_err) {
                    exp_err.clone()
                } else {
                    err_ty
                };
                let res = Type::Result(Box::new(ok_ty), Box::new(final_err));
                self.register_generic_type(&res);
                self.call_targets
                    .insert((span.start, span.end), CallTarget::Builtin(name));
                return Ok(res);
            }
            _ => {}
        }

        // Enum tuple-variant constructor?
        if let Some(ename) = self.variant_to_enum.get(&name).cloned() {
            if let Some(einfo) = self.enums.get(&ename).cloned() {
                let variant = einfo.variants.iter().find(|v| v.name == name).unwrap();
                if args.len() != variant.fields.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "variant '{}' expects {} argument(s), got {}",
                            name,
                            variant.fields.len(),
                            args.len()
                        ),
                        span,
                    ));
                }
                for (arg, expected_ty) in args.iter().zip(variant.fields.iter()) {
                    let aty = self.check_expr(arg, Some(expected_ty))?;
                    self.expect_or_coerce(expected_ty, &aty, arg.span)?;
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::EnumVariant {
                        enum_name: ename.clone(),
                        variant_name: name,
                    },
                );
                return Ok(Type::Enum(ename));
            } else if let Some(edef) = self.generic_enums.get(&ename).cloned() {
                let variant_def = edef
                    .variants
                    .iter()
                    .find(|v| v.name == name)
                    .unwrap()
                    .clone();
                if args.len() != variant_def.fields.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "variant '{}' expects {} argument(s), got {}",
                            name,
                            variant_def.fields.len(),
                            args.len()
                        ),
                        span,
                    ));
                }
                let mut arg_types = Vec::new();
                for arg in args {
                    arg_types.push(self.check_expr(arg, None)?);
                }
                let mut subst = BTreeMap::new();
                if let Some(Type::Enum(mangled)) = expected {
                    if let Some(einfo) = self.enums.get(mangled) {
                        if let Some(v) = einfo.variants.iter().find(|v| v.name == name) {
                            for (ft, at) in v.fields.iter().zip(arg_types.iter()) {
                                self.expect_type(ft, at, span)?;
                            }
                            self.call_targets.insert(
                                (span.start, span.end),
                                CallTarget::EnumVariant {
                                    enum_name: mangled.clone(),
                                    variant_name: name,
                                },
                            );
                            return Ok(Type::Enum(mangled.clone()));
                        }
                    }
                }
                for (ft, at) in variant_def.fields.iter().zip(arg_types.iter()) {
                    unify_type_expr(ft, at, &mut subst);
                }
                let mut concrete = Vec::new();
                for gp in &edef.generics {
                    let ct = subst.get(&gp.name).cloned().ok_or_else(|| {
                        Diagnostic::error(
                            format!(
                                "cannot infer generic parameter '{}' for variant '{}'",
                                gp.name, name
                            ),
                            span,
                        )
                    })?;
                    concrete.push(ct);
                }
                let ty = self.instantiate_generic_enum(&edef, &concrete, span)?;
                if let Type::Enum(mangled) = &ty {
                    self.call_targets.insert(
                        (span.start, span.end),
                        CallTarget::EnumVariant {
                            enum_name: mangled.clone(),
                            variant_name: name,
                        },
                    );
                }
                return Ok(ty);
            }
        }

        let call_name = self
            .current_module_ns
            .as_ref()
            .and_then(|ns| self.mod_fns.get(&(ns.clone(), name.clone())).cloned())
            .unwrap_or_else(|| name.clone());

        // Generic function call?
        if let Some(gfn) = self.generic_fns.get(&call_name).cloned() {
            if args.len() != gfn.params.len() {
                return Err(Diagnostic::error(
                    format!(
                        "function '{}' expects {} argument(s), got {}",
                        name,
                        gfn.params.len(),
                        args.len()
                    ),
                    span,
                ));
            }
            if gfn.is_unsafe && self.unsafe_depth == 0 {
                return Err(Diagnostic::error(
                    format!(
                        "call to unsafe function '{}' requires an 'unsafe:' block",
                        name
                    ),
                    span,
                ));
            }

            let mut subst = BTreeMap::new();
            if !explicit_type_args.is_empty() {
                if explicit_type_args.len() != gfn.generics.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "function '{}' expects {} type argument(s), got {}",
                            name,
                            gfn.generics.len(),
                            explicit_type_args.len()
                        ),
                        span,
                    ));
                }
                for (gp, ta) in gfn.generics.iter().zip(explicit_type_args.iter()) {
                    let ct = self.resolve_type(ta)?;
                    self.check_trait_bounds(&ct, &gp.bounds, span)?;
                    subst.insert(gp.name.clone(), ct);
                }
                for (arg, param) in args.iter().zip(gfn.params.iter()) {
                    let saved = std::mem::replace(&mut self.current_type_subst, subst.clone());
                    let expected_pty = self.resolve_type(&param.ty)?;
                    self.current_type_subst = saved;
                    let aty = self.check_expr(arg, Some(&expected_pty))?;
                    self.expect_or_coerce(&expected_pty, &aty, arg.span)?;
                }
            } else {
                let mut arg_types = Vec::new();
                for arg in args {
                    arg_types.push(self.check_expr(arg, None)?);
                }
                for (param, aty) in gfn.params.iter().zip(arg_types.iter()) {
                    unify_type_expr(&param.ty, aty, &mut subst);
                }
                for gp in &gfn.generics {
                    let ct = subst.get(&gp.name).cloned().ok_or_else(|| {
                        Diagnostic::error(
                            format!(
                                "cannot infer generic parameter '{}' in call to '{}'",
                                gp.name, name
                            ),
                            span,
                        )
                    })?;
                    self.check_trait_bounds(&ct, &gp.bounds, span)?;
                }
            }

            let concrete_args: Vec<Type> = gfn
                .generics
                .iter()
                .map(|gp| subst.get(&gp.name).unwrap().clone())
                .collect();
            let c_name = mangle_generic_name(&call_name, &concrete_args);
            let sig = self.check_fn(&gfn, None, subst, c_name.clone())?;
            self.call_targets
                .insert((span.start, span.end), CallTarget::Direct(c_name));
            return Ok(sig.return_type);
        }

        if !explicit_type_args.is_empty() {
            return Err(Diagnostic::error(
                format!("function '{}' does not take generic type arguments", name),
                callee.span,
            ));
        }

        // Concrete user-defined or extern function
        let sig = self.fns.get(&call_name).cloned().ok_or_else(|| {
            Diagnostic::error(format!("unknown function '{}'", name), callee.span)
        })?;

        if sig.is_unsafe && self.unsafe_depth == 0 {
            return Err(Diagnostic::error(
                format!(
                    "call to {} '{}' requires an 'unsafe:' block",
                    if sig.is_extern {
                        "extern function"
                    } else {
                        "unsafe function"
                    },
                    name
                ),
                span,
            ));
        }

        if args.len() != sig.params.len() {
            return Err(Diagnostic::error(
                format!(
                    "function '{}' expects {} argument(s), got {}",
                    name,
                    sig.params.len(),
                    args.len()
                ),
                span,
            ));
        }

        for (arg, (_, param_ty)) in args.iter().zip(sig.params.iter()) {
            let aty = self.check_expr(arg, Some(param_ty))?;
            self.expect_or_coerce(param_ty, &aty, arg.span)?;
        }

        self.call_targets
            .insert((span.start, span.end), CallTarget::Direct(call_name));
        Ok(sig.return_type)
    }

    pub(super) fn check_method_call(
        &mut self,
        receiver: &Expr,
        method: &str,
        args: &[Expr],
        expected: Option<&Type>,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        // 0. Standard library calls: `std.fs.read_to_string(...)` or `fs.read_to_string(...)`
        if let ExprKind::Field { object, field } = &receiver.kind {
            if let ExprKind::Var(root) = &object.kind {
                if root == "std" && self.lookup_var("std").is_none() {
                    return self.check_std_call(field, method, args, span);
                }
            }
        }
        if let ExprKind::Var(mod_name) = &receiver.kind {
            if self.std_modules.contains(mod_name) && self.lookup_var(mod_name).is_none() {
                return self.check_std_call(mod_name, method, args, span);
            }
        }

        // 1. Module-qualified function call: `math.add(1, 2)`
        if let ExprKind::Var(mod_name) = &receiver.kind {
            if self.module_aliases.contains(mod_name) && self.lookup_var(mod_name).is_none() {
                let target_key = self
                    .mod_fns
                    .get(&(mod_name.clone(), method.to_string()))
                    .cloned()
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!("module '{}' has no function '{}'", mod_name, method),
                            span,
                        )
                    })?;
                let fake_callee = Expr {
                    kind: ExprKind::Var(target_key),
                    span: receiver.span,
                };
                return self.check_call(&fake_callee, args, expected, span);
            }
        }

        // 2. Static methods on built-in types & enums & user impls
        match &receiver.kind {
            ExprKind::Var(name) if name == "String" && method == "from" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error("String.from(s) expects 1 argument", span));
                }
                let aty = self.check_expr(&args[0], Some(&Type::Str))?;
                self.expect_type(&Type::Str, &aty, args[0].span)?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("String.from".to_string()),
                );
                return Ok(Type::OwnedString);
            }
            ExprKind::Var(name) if name == "Vec" && method == "new" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error("Vec.new() expects 0 arguments", span));
                }
                let elem = match expected {
                    Some(Type::Vec(e)) => (**e).clone(),
                    _ => {
                        return Err(Diagnostic::error(
                            "cannot infer element type for Vec.new(); use 'let mut v: Vec[T] = Vec.new()' or 'Vec[T].new()'",
                            span,
                        ));
                    }
                };
                let vty = Type::Vec(Box::new(elem));
                self.register_generic_type(&vty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Vec.new".to_string()),
                );
                return Ok(vty);
            }
            ExprKind::TypeApp { name, type_args } if name == "Vec" && method == "new" => {
                if !args.is_empty() || type_args.len() != 1 {
                    return Err(Diagnostic::error(
                        "Vec[T].new() expects 0 arguments and 1 type arg",
                        span,
                    ));
                }
                let elem = self.resolve_type(&type_args[0])?;
                let vty = Type::Vec(Box::new(elem));
                self.register_generic_type(&vty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Vec.new".to_string()),
                );
                return Ok(vty);
            }
            ExprKind::Var(name) if name == "Box" && method == "new" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error("Box.new(val) expects 1 argument", span));
                }
                let inner_exp = match expected {
                    Some(Type::Box(t)) => Some(t.as_ref()),
                    _ => None,
                };
                let inner = self.check_expr(&args[0], inner_exp)?;
                let bty = Type::Box(Box::new(inner));
                self.register_generic_type(&bty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Box.new".to_string()),
                );
                return Ok(bty);
            }
            ExprKind::Var(name) if name == "Tensor" => {
                return self.check_tensor_static_call(method, args, span);
            }
            ExprKind::Var(name) if name == "Tape" && method == "new" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error("Tape.new() expects 0 arguments", span));
                }
                self.needs_math = true;
                self.uses_ml = true;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Tape.new".to_string()),
                );
                return Ok(Type::Tape);
            }
            ExprKind::Var(name) if name == "HashMap" && method == "new" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error("HashMap.new() expects 0 arguments", span));
                }
                let (k, v) = match expected {
                    Some(Type::HashMap(k, v)) => ((**k).clone(), (**v).clone()),
                    _ => {
                        return Err(Diagnostic::error(
                            "cannot infer key/value types for HashMap.new(); use 'let mut m: HashMap[K, V] = HashMap.new()' or 'HashMap[K, V].new()'",
                            span,
                        ));
                    }
                };
                let hty = Type::HashMap(Box::new(k), Box::new(v));
                self.register_generic_type(&hty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("HashMap.new".to_string()),
                );
                return Ok(hty);
            }
            ExprKind::TypeApp { name, type_args } if name == "HashMap" && method == "new" => {
                if !args.is_empty() || type_args.len() != 2 {
                    return Err(Diagnostic::error(
                        "HashMap[K, V].new() expects 0 arguments and 2 type args",
                        span,
                    ));
                }
                let k = self.resolve_type(&type_args[0])?;
                if !is_hashable_key(&k) {
                    return Err(Diagnostic::error(
                        format!(
                            "HashMap key type '{}' must be an integer, bool, str, or String",
                            k
                        ),
                        type_args[0].span,
                    ));
                }
                let v = self.resolve_type(&type_args[1])?;
                let hty = Type::HashMap(Box::new(k), Box::new(v));
                self.register_generic_type(&hty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("HashMap.new".to_string()),
                );
                return Ok(hty);
            }
            ExprKind::Var(name) if name == "Channel" && method == "new" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error("Channel.new() expects 0 arguments", span));
                }
                let inner = match expected {
                    Some(Type::Channel(t)) => (**t).clone(),
                    _ => {
                        return Err(Diagnostic::error(
                            "cannot infer element type for Channel.new(); use 'let ch: Channel[T] = Channel.new()' or 'Channel[T].new()'",
                            span,
                        ));
                    }
                };
                if !self.is_send(&inner) || Self::contains_borrowed_refs(&inner) {
                    return Err(Diagnostic::error(
                        format!(
                            "Channel element type '{}' must be Send and contain no borrowed references",
                            inner
                        ),
                        span,
                    ));
                }
                let cty = Type::Channel(Box::new(inner));
                self.register_generic_type(&cty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Channel.new".to_string()),
                );
                return Ok(cty);
            }
            ExprKind::TypeApp { name, type_args } if name == "Channel" && method == "new" => {
                if !args.is_empty() || type_args.len() != 1 {
                    return Err(Diagnostic::error(
                        "Channel[T].new() expects 0 arguments and 1 type arg",
                        span,
                    ));
                }
                let inner = self.resolve_type(&type_args[0])?;
                if !self.is_send(&inner) || Self::contains_borrowed_refs(&inner) {
                    return Err(Diagnostic::error(
                        format!(
                            "Channel element type '{}' must be Send and contain no borrowed references",
                            inner
                        ),
                        type_args[0].span,
                    ));
                }
                let cty = Type::Channel(Box::new(inner));
                self.register_generic_type(&cty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Channel.new".to_string()),
                );
                return Ok(cty);
            }
            ExprKind::Var(name) if name == "Mutex" && method == "new" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error("Mutex.new(val) expects 1 argument", span));
                }
                let inner_exp = match expected {
                    Some(Type::Mutex(t)) => Some(t.as_ref()),
                    _ => None,
                };
                let inner = self.check_expr(&args[0], inner_exp)?;
                if !self.is_send(&inner) || Self::contains_borrowed_refs(&inner) {
                    return Err(Diagnostic::error(
                        format!(
                            "Mutex inner type '{}' must be Send and contain no borrowed references",
                            inner
                        ),
                        args[0].span,
                    ));
                }
                let mty = Type::Mutex(Box::new(inner));
                self.register_generic_type(&mty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Mutex.new".to_string()),
                );
                return Ok(mty);
            }
            ExprKind::TypeApp { name, type_args } if name == "Mutex" && method == "new" => {
                if args.len() != 1 || type_args.len() != 1 {
                    return Err(Diagnostic::error(
                        "Mutex[T].new(val) expects 1 argument and 1 type arg",
                        span,
                    ));
                }
                let inner = self.resolve_type(&type_args[0])?;
                if !self.is_send(&inner) || Self::contains_borrowed_refs(&inner) {
                    return Err(Diagnostic::error(
                        format!(
                            "Mutex inner type '{}' must be Send and contain no borrowed references",
                            inner
                        ),
                        type_args[0].span,
                    ));
                }
                let val_ty = self.check_expr(&args[0], Some(&inner))?;
                self.expect_or_coerce(&inner, &val_ty, args[0].span)?;
                let mty = Type::Mutex(Box::new(inner));
                self.register_generic_type(&mty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Mutex.new".to_string()),
                );
                return Ok(mty);
            }
            ExprKind::TypeApp { name, type_args } if name == "Box" && method == "new" => {
                if args.len() != 1 || type_args.len() != 1 {
                    return Err(Diagnostic::error(
                        "Box[T].new(val) expects 1 argument and 1 type arg",
                        span,
                    ));
                }
                let inner = self.resolve_type(&type_args[0])?;
                let val_ty = self.check_expr(&args[0], Some(&inner))?;
                self.expect_or_coerce(&inner, &val_ty, args[0].span)?;
                let bty = Type::Box(Box::new(inner));
                self.register_generic_type(&bty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Box.new".to_string()),
                );
                return Ok(bty);
            }
            ExprKind::Var(name) if name == "Tensor" => {
                return self.check_tensor_static_call(method, args, span);
            }
            ExprKind::Var(name) if name == "Tape" && method == "new" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error("Tape.new() expects 0 arguments", span));
                }
                self.needs_math = true;
                self.uses_ml = true;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Tape.new".to_string()),
                );
                return Ok(Type::Tape);
            }
            ExprKind::Var(name) if self.enums.contains_key(name) => {
                let einfo = self.enums.get(name).unwrap().clone();
                let variant = einfo
                    .variants
                    .iter()
                    .find(|v| v.name == method)
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!("enum '{}' has no variant '{}'", name, method),
                            span,
                        )
                    })?;
                if args.len() != variant.fields.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "variant '{}.{}' expects {} argument(s), got {}",
                            name,
                            method,
                            variant.fields.len(),
                            args.len()
                        ),
                        span,
                    ));
                }
                for (arg, expected_ty) in args.iter().zip(variant.fields.iter()) {
                    let aty = self.check_expr(arg, Some(expected_ty))?;
                    self.expect_or_coerce(expected_ty, &aty, arg.span)?;
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::EnumVariant {
                        enum_name: name.clone(),
                        variant_name: method.to_string(),
                    },
                );
                return Ok(Type::Enum(name.clone()));
            }
            ExprKind::Var(name)
                if self.generic_enums.contains_key(name)
                    && self
                        .generic_enums
                        .get(name)
                        .map_or(false, |e| e.variants.iter().any(|v| v.name == method)) =>
            {
                let edef = self.generic_enums.get(name).unwrap().clone();
                let variant_def = edef
                    .variants
                    .iter()
                    .find(|v| v.name == method)
                    .unwrap()
                    .clone();
                if args.len() != variant_def.fields.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "variant '{}.{}' expects {} argument(s), got {}",
                            name,
                            method,
                            variant_def.fields.len(),
                            args.len()
                        ),
                        span,
                    ));
                }
                let mut arg_types = Vec::new();
                for arg in args {
                    arg_types.push(self.check_expr(arg, None)?);
                }
                if let Some(Type::Enum(mangled)) = expected {
                    if mangled.starts_with(&format!("{}__", name)) {
                        let matched_fields = self.enums.get(mangled).and_then(|einfo| {
                            einfo
                                .variants
                                .iter()
                                .find(|v| v.name == method)
                                .map(|v| v.fields.clone())
                        });
                        if let Some(fields) = matched_fields {
                            for ((ft, at), arg) in
                                fields.iter().zip(arg_types.iter()).zip(args.iter())
                            {
                                self.expect_or_coerce(ft, at, arg.span)?;
                            }
                            self.call_targets.insert(
                                (span.start, span.end),
                                CallTarget::EnumVariant {
                                    enum_name: mangled.clone(),
                                    variant_name: method.to_string(),
                                },
                            );
                            return Ok(Type::Enum(mangled.clone()));
                        }
                    }
                }
                let mut subst = BTreeMap::new();
                for (ft, at) in variant_def.fields.iter().zip(arg_types.iter()) {
                    unify_type_expr(ft, at, &mut subst);
                }
                let mut concrete = Vec::new();
                for gp in &edef.generics {
                    let ct = subst.get(&gp.name).cloned().ok_or_else(|| {
                        Diagnostic::error(
                            format!(
                                "cannot infer generic parameter '{}' for '{}.{}'",
                                gp.name, name, method
                            ),
                            span,
                        )
                    })?;
                    concrete.push(ct);
                }
                let ty = self.instantiate_generic_enum(&edef, &concrete, span)?;
                if let Type::Enum(mangled) = &ty {
                    self.call_targets.insert(
                        (span.start, span.end),
                        CallTarget::EnumVariant {
                            enum_name: mangled.clone(),
                            variant_name: method.to_string(),
                        },
                    );
                }
                return Ok(ty);
            }
            ExprKind::Var(name)
                if (self.structs.contains_key(name)
                    || self.enums.contains_key(name)
                    || self.generic_structs.contains_key(name)
                    || self.generic_enums.contains_key(name)
                    || is_builtin_impl_type(name))
                    && self.lookup_var(name).is_none() =>
            {
                return self.check_assoc_fn_call(name, &[], method, args, span);
            }
            ExprKind::TypeApp { name, type_args }
                if self.structs.contains_key(name)
                    || self.generic_structs.contains_key(name)
                    || self.enums.contains_key(name)
                    || self.generic_enums.contains_key(name) =>
            {
                return self.check_assoc_fn_call(name, type_args, method, args, span);
            }
            _ => {}
        }

        // 3. Instance method calls
        let recv_ty = self.check_expr_borrow_read(receiver)?;
        let base_ty = peel_ref(&recv_ty).clone();

        if let Type::DynTrait(trait_name) = &base_ty {
            return self.check_dyn_method_call(&recv_ty, trait_name, method, args, span);
        }

        // Built-in methods on str, String, Vec, Slice, Box, RawPtr
        match (&base_ty, method) {
            (
                Type::Str | Type::OwnedString | Type::Vec(_) | Type::Slice(_) | Type::HashMap(_, _),
                "len",
            ) => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".len() takes 0 arguments", span));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("len".to_string()),
                );
                return Ok(Type::I64);
            }
            (Type::Vec(_) | Type::Slice(_) | Type::HashMap(_, _), "is_empty") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".is_empty() takes 0 arguments", span));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("is_empty".to_string()),
                );
                return Ok(Type::Bool);
            }
            (Type::Str | Type::OwnedString, "contains" | "starts_with" | "ends_with") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        format!(".{}(s) takes 1 argument", method),
                        span,
                    ));
                }
                self.check_str_like_arg(&args[0])?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin(format!("str.{}", method)),
                );
                return Ok(Type::Bool);
            }
            (Type::Str | Type::OwnedString, "trim") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".trim() takes 0 arguments", span));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("str.trim".to_string()),
                );
                return Ok(Type::OwnedString);
            }
            (Type::Str | Type::OwnedString, "split") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".split(delim) takes 1 argument", span));
                }
                self.check_str_like_arg(&args[0])?;
                let vty = Type::Vec(Box::new(Type::OwnedString));
                self.register_generic_type(&vty);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("str.split".to_string()),
                );
                return Ok(vty);
            }
            (Type::HashMap(k, v), "insert") => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        ".insert(key, val) takes 2 arguments",
                        span,
                    ));
                }
                self.ensure_mut_receiver(receiver, "HashMap", span)?;
                let kty = self.check_expr(&args[0], Some(k))?;
                self.expect_type(k, &kty, args[0].span)?;
                let vty = self.check_expr(&args[1], Some(v))?;
                self.expect_or_coerce(v, &vty, args[1].span)?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("HashMap.insert".to_string()),
                );
                return Ok(Type::Unit);
            }
            (Type::HashMap(k, v), "get") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".get(key) takes 1 argument", span));
                }
                if !v.is_copy() {
                    return Err(Diagnostic::error(
                        format!("cannot .get() non-Copy value type '{}' from HashMap", v),
                        span,
                    ));
                }
                self.check_hashmap_lookup_key(k, &args[0])?;
                let opt = Type::Option(v.clone());
                self.register_generic_type(&opt);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("HashMap.get".to_string()),
                );
                return Ok(opt);
            }
            (Type::HashMap(k, _), "contains_key") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        ".contains_key(key) takes 1 argument",
                        span,
                    ));
                }
                self.check_hashmap_lookup_key(k, &args[0])?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("HashMap.contains_key".to_string()),
                );
                return Ok(Type::Bool);
            }
            (Type::HashMap(k, v), "remove") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".remove(key) takes 1 argument", span));
                }
                self.ensure_mut_receiver(receiver, "HashMap", span)?;
                self.check_hashmap_lookup_key(k, &args[0])?;
                let opt = Type::Option(v.clone());
                self.register_generic_type(&opt);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("HashMap.remove".to_string()),
                );
                return Ok(opt);
            }
            (Type::OwnedString, "clone") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".clone() takes 0 arguments", span));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("String.clone".to_string()),
                );
                return Ok(Type::OwnedString);
            }
            (Type::OwnedString, "as_str") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".as_str() takes 0 arguments", span));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("String.as_str".to_string()),
                );
                return Ok(Type::Str);
            }
            (Type::OwnedString, "push_str") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".push_str(s) takes 1 argument", span));
                }
                self.ensure_mut_receiver(receiver, "String", span)?;
                let aty = self.check_expr(&args[0], Some(&Type::Str))?;
                self.expect_type(&Type::Str, &aty, args[0].span)?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("String.push_str".to_string()),
                );
                return Ok(Type::Unit);
            }
            (Type::Vec(elem), "push") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".push(val) takes 1 argument", span));
                }
                if let (Some(&par_depth), Some(root_name)) =
                    (self.parallel_scopes.last(), Self::expr_root_var(receiver))
                {
                    if let Some((_, d)) = self.lookup_var_with_depth(root_name) {
                        if Self::contains_join_handle(elem) && d <= par_depth {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot push 'JoinHandle' into Vec '{}' declared outside 'parallel:'",
                                    root_name
                                ),
                                span,
                            ));
                        }
                    }
                }
                self.ensure_mut_receiver(receiver, "Vec", span)?;
                let aty = self.check_expr(&args[0], Some(elem))?;
                self.expect_or_coerce(elem, &aty, args[0].span)?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Vec.push".to_string()),
                );
                return Ok(Type::Unit);
            }
            (Type::Vec(elem), "pop") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".pop() takes 0 arguments", span));
                }
                self.ensure_mut_receiver(receiver, "Vec", span)?;
                let opt = Type::Option(elem.clone());
                self.register_generic_type(&opt);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Vec.pop".to_string()),
                );
                return Ok(opt);
            }
            (Type::Vec(elem) | Type::Slice(elem), "get") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".get(index) takes 1 argument", span));
                }
                if !elem.is_copy() {
                    return Err(Diagnostic::error(
                        format!("cannot .get() non-Copy element type '{}'", elem),
                        span,
                    ));
                }
                let ity = self.check_expr(&args[0], Some(&Type::I64))?;
                if !ity.is_integer() {
                    return Err(Diagnostic::error("index must be an integer", args[0].span));
                }
                let opt = Type::Option(elem.clone());
                self.register_generic_type(&opt);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("get".to_string()),
                );
                return Ok(opt);
            }
            (Type::Vec(elem) | Type::Slice(elem), "at") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".at(index) takes 1 argument", span));
                }
                let ity = self.check_expr(&args[0], Some(&Type::I64))?;
                if !ity.is_integer() {
                    return Err(Diagnostic::error("index must be an integer", args[0].span));
                }
                let ref_ty = Type::Ref {
                    is_mut: false,
                    inner: elem.clone(),
                };
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("at".to_string()),
                );
                return Ok(ref_ty);
            }
            (Type::Vec(elem), "as_slice") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".as_slice() takes 0 arguments", span));
                }
                let sl = Type::Slice(elem.clone());
                self.register_generic_type(&sl);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Vec.as_slice".to_string()),
                );
                return Ok(sl);
            }
            (Type::Vec(elem), "clone") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".clone() takes 0 arguments", span));
                }
                if !elem.is_copy() && **elem != Type::OwnedString {
                    return Err(Diagnostic::error(
                        format!("cannot clone Vec of non-Copy type '{}'", elem),
                        span,
                    ));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Vec.clone".to_string()),
                );
                return Ok(Type::Vec(elem.clone()));
            }
            (Type::Vec(elem) | Type::Slice(elem), "map") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".map(fn) takes 1 argument", span));
                }
                if !elem.is_copy() {
                    return Err(Diagnostic::error(
                        format!("cannot .map() non-Copy element type '{}'", elem),
                        span,
                    ));
                }
                let fn_ty =
                    self.check_fn_arg_with_params(&args[0], &[(*elem).as_ref().clone()], None)?;
                let ret_ty = match fn_ty {
                    Type::Fn { ret, .. } => *ret,
                    _ => unreachable!(),
                };
                let out_vec = Type::Vec(Box::new(ret_ty));
                self.register_generic_type(&out_vec);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("col.map".to_string()),
                );
                return Ok(out_vec);
            }
            (Type::Vec(elem) | Type::Slice(elem), "filter") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".filter(pred) takes 1 argument", span));
                }
                if !elem.is_copy() {
                    return Err(Diagnostic::error(
                        format!("cannot .filter() non-Copy element type '{}'", elem),
                        span,
                    ));
                }
                self.check_fn_arg_with_params(
                    &args[0],
                    &[(*elem).as_ref().clone()],
                    Some(&Type::Bool),
                )?;
                let out_vec = Type::Vec(elem.clone());
                self.register_generic_type(&out_vec);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("col.filter".to_string()),
                );
                return Ok(out_vec);
            }
            (Type::Vec(elem) | Type::Slice(elem), "any" | "all") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        format!(".{}(pred) takes 1 argument", method),
                        span,
                    ));
                }
                if !elem.is_copy() {
                    return Err(Diagnostic::error(
                        format!("cannot .{}() non-Copy element type '{}'", method, elem),
                        span,
                    ));
                }
                self.check_fn_arg_with_params(
                    &args[0],
                    &[(*elem).as_ref().clone()],
                    Some(&Type::Bool),
                )?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin(format!("col.{}", method)),
                );
                return Ok(Type::Bool);
            }
            (Type::Vec(elem) | Type::Slice(elem), "for_each") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".for_each(fn) takes 1 argument", span));
                }
                if !elem.is_copy() {
                    return Err(Diagnostic::error(
                        format!("cannot .for_each() non-Copy element type '{}'", elem),
                        span,
                    ));
                }
                self.check_fn_arg_with_params(
                    &args[0],
                    &[(*elem).as_ref().clone()],
                    Some(&Type::Unit),
                )?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("col.for_each".to_string()),
                );
                return Ok(Type::Unit);
            }
            (Type::Box(inner), "into_inner") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".into_inner() takes 0 arguments", span));
                }
                match &receiver.kind {
                    ExprKind::Var(vname) => {
                        self.consume_var(vname, receiver.span)?;
                    }
                    ExprKind::SelfVal => {
                        self.consume_var("self", receiver.span)?;
                    }
                    ExprKind::Field { .. } | ExprKind::Deref(_) => {
                        return Err(Diagnostic::error(
                            "cannot move Box out of borrowed field or reference via '.into_inner()'",
                            span,
                        ));
                    }
                    _ => {}
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Box.into_inner".to_string()),
                );
                return Ok((**inner).clone());
            }
            (Type::Option(_), "is_some" | "is_none") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        format!(".{}() takes 0 arguments", method),
                        span,
                    ));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin(format!("Option.{}", method)),
                );
                return Ok(Type::Bool);
            }
            (Type::Option(inner), "unwrap_or") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        ".unwrap_or(default) takes 1 argument",
                        span,
                    ));
                }
                if !inner.is_copy() {
                    return Err(Diagnostic::error(
                        format!("cannot .unwrap_or() non-Copy Option type '{}'", inner),
                        span,
                    ));
                }
                let dty = self.check_expr(&args[0], Some(inner))?;
                self.expect_or_coerce(inner, &dty, args[0].span)?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Option.unwrap_or".to_string()),
                );
                return Ok((**inner).clone());
            }
            (Type::Result(_, _), "is_ok" | "is_err") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        format!(".{}() takes 0 arguments", method),
                        span,
                    ));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin(format!("Result.{}", method)),
                );
                return Ok(Type::Bool);
            }
            (Type::Result(ok, _), "unwrap_or") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        ".unwrap_or(default) takes 1 argument",
                        span,
                    ));
                }
                if !ok.is_copy() {
                    return Err(Diagnostic::error(
                        format!("cannot .unwrap_or() non-Copy Result type '{}'", ok),
                        span,
                    ));
                }
                let dty = self.check_expr(&args[0], Some(ok))?;
                self.expect_or_coerce(ok, &dty, args[0].span)?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Result.unwrap_or".to_string()),
                );
                return Ok((**ok).clone());
            }
            (Type::JoinHandle(inner), "join") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".join() takes 0 arguments", span));
                }
                match &receiver.kind {
                    ExprKind::Var(vname) => {
                        self.consume_var(vname, receiver.span)?;
                    }
                    ExprKind::SelfVal => {
                        self.consume_var("self", receiver.span)?;
                    }
                    ExprKind::Field { .. } | ExprKind::Deref(_) => {
                        return Err(Diagnostic::error(
                            "cannot move JoinHandle out of borrowed field or reference via '.join()'",
                            span,
                        ));
                    }
                    _ => {}
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("JoinHandle.join".to_string()),
                );
                return Ok((**inner).clone());
            }
            (Type::Channel(inner), "send") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".send(val) takes 1 argument", span));
                }
                let aty = self.check_expr(&args[0], Some(inner))?;
                self.expect_or_coerce(inner, &aty, args[0].span)?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Channel.send".to_string()),
                );
                return Ok(Type::Unit);
            }
            (Type::Channel(inner), "recv") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".recv() takes 0 arguments", span));
                }
                let opt = Type::Option(inner.clone());
                self.register_generic_type(&opt);
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Channel.recv".to_string()),
                );
                return Ok(opt);
            }
            (Type::Channel(_), "close") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".close() takes 0 arguments", span));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Channel.close".to_string()),
                );
                return Ok(Type::Unit);
            }
            (Type::Mutex(inner), "with") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".with(fn) takes 1 argument", span));
                }
                let param_ty = Type::Ref {
                    is_mut: true,
                    inner: inner.clone(),
                };
                let fn_ty = self.check_fn_arg_with_params(&args[0], &[param_ty], None)?;
                let ret_ty = match fn_ty {
                    Type::Fn { ret, .. } => *ret,
                    _ => unreachable!(),
                };
                if Self::contains_borrowed_refs(&ret_ty) {
                    return Err(Diagnostic::error(
                        "Mutex.with(...) cannot return a borrowed reference escaping the lock",
                        span,
                    ));
                }
                if !self.is_send(&ret_ty) {
                    return Err(Diagnostic::error(
                        format!("Mutex.with(...) return type '{}' must be Send", ret_ty),
                        span,
                    ));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Mutex.with".to_string()),
                );
                return Ok(ret_ty);
            }
            (Type::Mutex(inner), "get") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".get() takes 0 arguments", span));
                }
                if !inner.is_copy() {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot .get() non-Copy type '{}' from Mutex; use '.with(|v| ...)'",
                            inner
                        ),
                        span,
                    ));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Mutex.get".to_string()),
                );
                return Ok((**inner).clone());
            }
            (Type::Mutex(inner), "set") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".set(val) takes 1 argument", span));
                }
                let aty = self.check_expr(&args[0], Some(inner))?;
                self.expect_or_coerce(inner, &aty, args[0].span)?;
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("Mutex.set".to_string()),
                );
                return Ok(Type::Unit);
            }
            (Type::RawPtr { .. }, "is_null") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".is_null() takes 0 arguments", span));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("ptr.is_null".to_string()),
                );
                return Ok(Type::Bool);
            }
            (Type::RawPtr { .. }, "offset") => {
                if self.unsafe_depth == 0 {
                    return Err(Diagnostic::error(
                        "pointer arithmetic '.offset()' requires an 'unsafe:' block",
                        span,
                    ));
                }
                if args.len() != 1 {
                    return Err(Diagnostic::error(".offset(n) takes 1 argument", span));
                }
                let nty = self.check_expr(&args[0], Some(&Type::I64))?;
                if !nty.is_integer() {
                    return Err(Diagnostic::error("offset must be an integer", args[0].span));
                }
                self.call_targets.insert(
                    (span.start, span.end),
                    CallTarget::Builtin("ptr.offset".to_string()),
                );
                return Ok(base_ty);
            }
            (Type::Tensor, _) => {
                if let Some(res) = self.check_tensor_method_call(receiver, method, args, span)? {
                    return Ok(res);
                }
            }
            (Type::Tape, _) => {
                if let Some(res) = self.check_tape_method_call(receiver, method, args, span)? {
                    return Ok(res);
                }
            }
            _ => {}
        }

        // 4. User-defined `impl` / `trait` methods!
        self.check_user_method_call(receiver, &base_ty, method, args, span)
    }

    pub(super) fn check_assoc_fn_call(
        &mut self,
        type_name: &str,
        type_args: &[TypeExpr],
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        let mut concrete_target = None;
        let mut template_subst = BTreeMap::new();

        if !type_args.is_empty() {
            if let Some(gs) = self.generic_structs.get(type_name).cloned() {
                let mut concrete = Vec::new();
                for ta in type_args {
                    concrete.push(self.resolve_type(ta)?);
                }
                concrete_target = Some(self.instantiate_generic_struct(&gs, &concrete, span)?);
                for (gp, ct) in gs.generics.iter().zip(concrete.iter()) {
                    template_subst.insert(gp.name.clone(), ct.clone());
                }
            } else if let Some(ge) = self.generic_enums.get(type_name).cloned() {
                let mut concrete = Vec::new();
                for ta in type_args {
                    concrete.push(self.resolve_type(ta)?);
                }
                let ety = self.instantiate_generic_enum(&ge, &concrete, span)?;
                if let Type::Enum(mangled) = &ety {
                    if let Some(einfo) = self.enums.get(mangled).cloned() {
                        if let Some(variant) = einfo.variants.iter().find(|v| v.name == method) {
                            if args.len() != variant.fields.len() {
                                return Err(Diagnostic::error(
                                    format!(
                                        "variant '{}.{}' expects {} argument(s), got {}",
                                        type_name,
                                        method,
                                        variant.fields.len(),
                                        args.len()
                                    ),
                                    span,
                                ));
                            }
                            for (arg, expected_ty) in args.iter().zip(variant.fields.iter()) {
                                let aty = self.check_expr(arg, Some(expected_ty))?;
                                self.expect_or_coerce(expected_ty, &aty, arg.span)?;
                            }
                            self.call_targets.insert(
                                (span.start, span.end),
                                CallTarget::EnumVariant {
                                    enum_name: mangled.clone(),
                                    variant_name: method.to_string(),
                                },
                            );
                            return Ok(ety);
                        }
                    }
                }
                concrete_target = Some(ety);
                for (gp, ct) in ge.generics.iter().zip(concrete.iter()) {
                    template_subst.insert(gp.name.clone(), ct.clone());
                }
            }
        } else if self.structs.contains_key(type_name) {
            concrete_target = Some(Type::Struct(type_name.to_string()));
        } else if self.enums.contains_key(type_name) {
            concrete_target = Some(Type::Enum(type_name.to_string()));
        } else if let Some(prim_ty) = builtin_impl_type(type_name) {
            concrete_target = Some(prim_ty);
        }

        let candidates: Vec<_> = self
            .method_templates
            .iter()
            .filter(|t| t.target_name == type_name && t.fn_def.name == method)
            .cloned()
            .collect();

        for tpl in candidates {
            if tpl.fn_def.receiver.is_some() {
                return Err(Diagnostic::error(
                    format!("'{}.{}' requires a receiver instance", type_name, method),
                    span,
                ));
            }
            if tpl.fn_def.is_unsafe && self.unsafe_depth == 0 {
                return Err(Diagnostic::error(
                    format!(
                        "call to unsafe function '{}.{}' requires 'unsafe:'",
                        type_name, method
                    ),
                    span,
                ));
            }
            if args.len() != tpl.fn_def.params.len() {
                return Err(Diagnostic::error(
                    format!(
                        "'{}.{}' expects {} argument(s), got {}",
                        type_name,
                        method,
                        tpl.fn_def.params.len(),
                        args.len()
                    ),
                    span,
                ));
            }
            let self_ty = concrete_target
                .clone()
                .ok_or_else(|| Diagnostic::error("cannot infer generic type arguments", span))?;
            let type_key = base_type_name(&self_ty);
            let c_name = method_c_name(&type_key, method);
            let sig = self.check_fn(
                &tpl.fn_def,
                Some(self_ty),
                template_subst.clone(),
                c_name.clone(),
            )?;
            for (arg, (_, pty)) in args.iter().zip(sig.params.iter()) {
                let aty = self.check_expr(arg, Some(pty))?;
                self.expect_or_coerce(pty, &aty, arg.span)?;
            }
            self.call_targets
                .insert((span.start, span.end), CallTarget::AssocFn { c_name });
            return Ok(sig.return_type);
        }

        Err(Diagnostic::error(
            format!(
                "type '{}' has no associated function '{}'",
                type_name, method
            ),
            span,
        ))
    }

    pub(super) fn check_user_method_call(
        &mut self,
        receiver: &Expr,
        base_ty: &Type,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        let type_key = base_type_name(base_ty);
        // Strip mangled generic suffix to find matching impl template if needed
        let raw_name = type_key.split("__").next().unwrap_or(&type_key).to_string();

        let tpl = self
            .method_templates
            .iter()
            .find(|t| {
                (t.target_name == type_key || t.target_name == raw_name)
                    && t.fn_def.name == method
                    && t.fn_def.receiver.is_some()
            })
            .cloned()
            .ok_or_else(|| {
                Diagnostic::error(
                    format!("type '{}' has no method '{}'", base_ty, method),
                    span,
                )
            })?;

        let recv_kind = tpl.fn_def.receiver.unwrap();
        if tpl.fn_def.is_unsafe && self.unsafe_depth == 0 {
            return Err(Diagnostic::error(
                format!(
                    "call to unsafe method '{}' requires an 'unsafe:' block",
                    method
                ),
                span,
            ));
        }

        match recv_kind {
            ReceiverKind::Ref { is_mut: true } => {
                self.ensure_mut_receiver(receiver, &type_key, span)?;
            }
            ReceiverKind::Value { .. } => match &receiver.kind {
                ExprKind::Var(vname) => {
                    self.consume_var(vname, receiver.span)?;
                }
                ExprKind::SelfVal => {
                    self.consume_var("self", receiver.span)?;
                }
                ExprKind::Field { .. } | ExprKind::Deref(_) if !base_ty.is_copy() => {
                    return Err(Diagnostic::error(
                            format!(
                                "cannot move non-Copy value of type '{}' out of borrowed field or reference to call '{}'",
                                base_ty, method
                            ),
                            span,
                        ));
                }
                _ => {}
            },
            ReceiverKind::Ref { is_mut: false } => {}
        }

        // Reconstruct subst map if impl has generics matching a generic struct/enum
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

        let c_name = method_c_name(&type_key, method);
        let sig = self.check_fn(&tpl.fn_def, Some(base_ty.clone()), subst, c_name.clone())?;

        if args.len() != sig.params.len() {
            return Err(Diagnostic::error(
                format!(
                    "method '{}' expects {} argument(s), got {}",
                    method,
                    sig.params.len(),
                    args.len()
                ),
                span,
            ));
        }

        for (arg, (_, pty)) in args.iter().zip(sig.params.iter()) {
            let aty = self.check_expr(arg, Some(pty))?;
            self.expect_or_coerce(pty, &aty, arg.span)?;
        }

        self.call_targets.insert(
            (span.start, span.end),
            CallTarget::Method {
                c_name,
                receiver: recv_kind,
            },
        );
        Ok(sig.return_type)
    }

    pub(super) fn check_format_print_args(
        &mut self,
        fn_name: &str,
        args: &[Expr],
        allow_empty: bool,
        span: Span,
    ) -> Result<(), Diagnostic> {
        if args.is_empty() {
            if !allow_empty {
                return Err(Diagnostic::error(
                    format!("{}() requires at least 1 argument", fn_name),
                    span,
                ));
            }
            return Ok(());
        }
        let first_ty = self.check_expr_borrow_read(&args[0])?;
        if args.len() > 1 {
            if first_ty != Type::Str || !matches!(args[0].kind, ExprKind::Str(_)) {
                return Err(Diagnostic::error(
                    format!("format string in {} must be a 'str' literal", fn_name),
                    args[0].span,
                ));
            }
            for arg in &args[1..] {
                let aty = self.check_expr_borrow_read(arg)?;
                if !is_printable(&aty) {
                    return Err(Diagnostic::error(
                        format!("type '{}' cannot be formatted with '{{}}'", aty),
                        arg.span,
                    ));
                }
            }
        } else if !is_printable(&first_ty) {
            return Err(Diagnostic::error(
                format!("type '{}' cannot be printed directly", first_ty),
                args[0].span,
            ));
        }
        Ok(())
    }

    pub(super) fn check_str_like_arg(&mut self, arg: &Expr) -> Result<(), Diagnostic> {
        let ty = self.check_expr_borrow_read(arg)?;
        let base = peel_ref(&ty);
        if matches!(base, Type::Str | Type::OwnedString) {
            Ok(())
        } else {
            Err(Diagnostic::error(
                format!("expected 'str' or '&String', found '{}'", ty),
                arg.span,
            ))
        }
    }

    pub(super) fn check_hashmap_lookup_key(
        &mut self,
        key_ty: &Type,
        arg: &Expr,
    ) -> Result<(), Diagnostic> {
        if *key_ty == Type::OwnedString {
            return self.check_str_like_arg(arg);
        }
        let actual = if matches!(arg.kind, ExprKind::Int(_)) {
            self.check_expr(arg, Some(key_ty))?
        } else {
            self.check_expr_borrow_read(arg)?
        };
        let base = peel_ref(&actual);
        self.expect_type(key_ty, base, arg.span)
    }

    pub(super) fn check_std_call(
        &mut self,
        mod_name: &str,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        if !matches!(mod_name, "fs" | "io" | "env" | "ml") {
            return Err(Diagnostic::error(
                format!("unknown standard module 'std.{}'", mod_name),
                span,
            ));
        }
        if !self.std_modules.contains(mod_name) {
            return Err(Diagnostic::error(
                format!(
                    "standard module 'std.{}' is not imported; add 'import std.{}'",
                    mod_name, mod_name
                ),
                span,
            ));
        }

        let ret = match (mod_name, method) {
            ("fs", "read_to_string") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "std.fs.read_to_string(path) expects 1 argument",
                        span,
                    ));
                }
                self.check_str_like_arg(&args[0])?;
                Type::Result(Box::new(Type::OwnedString), Box::new(Type::Str))
            }
            ("fs", "write_file") => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        "std.fs.write_file(path, content) expects 2 arguments",
                        span,
                    ));
                }
                self.check_str_like_arg(&args[0])?;
                self.check_str_like_arg(&args[1])?;
                Type::Result(Box::new(Type::Unit), Box::new(Type::Str))
            }
            ("fs", "exists") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "std.fs.exists(path) expects 1 argument",
                        span,
                    ));
                }
                self.check_str_like_arg(&args[0])?;
                Type::Bool
            }
            ("io", "read_line") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        "std.io.read_line() expects 0 arguments",
                        span,
                    ));
                }
                Type::Result(Box::new(Type::OwnedString), Box::new(Type::Str))
            }
            ("io", "eprintln") => {
                self.check_format_print_args("eprintln", args, true, span)?;
                Type::Unit
            }
            ("io", "eprint") => {
                self.check_format_print_args("eprint", args, false, span)?;
                Type::Unit
            }
            ("env", "args") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        "std.env.args() expects 0 arguments",
                        span,
                    ));
                }
                Type::Vec(Box::new(Type::OwnedString))
            }
            ("env", "var") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "std.env.var(name) expects 1 argument",
                        span,
                    ));
                }
                self.check_str_like_arg(&args[0])?;
                Type::Option(Box::new(Type::OwnedString))
            }
            ("ml", _) => return self.check_std_ml_call(method, args, span),
            _ => {
                return Err(Diagnostic::error(
                    format!(
                        "standard module 'std.{}' has no function '{}'",
                        mod_name, method
                    ),
                    span,
                ));
            }
        };

        self.register_generic_type(&ret);
        self.call_targets.insert(
            (span.start, span.end),
            CallTarget::Builtin(format!("std.{}.{}", mod_name, method)),
        );
        Ok(ret)
    }
}
