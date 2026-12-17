use crate::checker::CallTarget;
use crate::types::{sanitize_c_ident, Type};

use super::*;

impl<'a> Codegen<'a> {
    pub(super) fn emit_expr(&mut self, expr: &Expr) -> String {
        let raw = self.emit_expr_inner(expr);
        if let Some((trait_name, type_key)) = self.info().dyn_coercions.get(&expr.span.id).cloned()
        {
            let tsan = sanitize_c_ident(&trait_name);
            let ksan = sanitize_c_ident(&type_key);
            return format!(
                "((kr_Dyn_{}){{ (void*)({}), &_kr_vt_{}_{} }})",
                tsan, raw, tsan, ksan
            );
        }
        raw
    }

    pub(super) fn emit_expr_inner(&mut self, expr: &Expr) -> String {
        match &expr.kind {
            ExprKind::Int(v) => format!("((int64_t){})", v),
            ExprKind::Float(v) => {
                let s = format!("{:?}", v);
                if s.contains('.') || s.contains('e') || s.contains('E') {
                    s
                } else {
                    format!("{}.0", s)
                }
            }
            ExprKind::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            ExprKind::Str(s) => c_string_literal(s),
            ExprKind::Unit => "((void)0)".to_string(),
            ExprKind::SelfVal => {
                let ty = self.expr_type(expr);
                self.mark_moved_name("self", &ty);
                "self".to_string()
            }
            ExprKind::VecLit(elements) => {
                let vty = self.expr_type(expr);
                let vname = vty.mangle_c_ident();
                let tmp = self.fresh_tmp("vec");
                self.line(&format!("{} {} = krypt_new_{}();", vname, tmp, vname));
                for el in elements {
                    let ec = self.emit_expr(el);
                    self.line(&format!("krypt_push_{}(&{}, {});", vname, tmp, ec));
                }
                tmp
            }
            ExprKind::Var(name) => {
                if name == "None" {
                    let ty = self.expr_type(expr);
                    let cname = ty.mangle_c_ident();
                    let tmp = self.fresh_tmp("none");
                    self.line(&format!("{} {};", cname, tmp));
                    self.line(&format!("{}.is_some = false;", tmp));
                    return tmp;
                }
                if let Some(ename) = self
                    .info()
                    .enum_variant_types
                    .get(&expr.span.id)
                    .cloned()
                    .or_else(|| self.variant_to_enum.get(name).cloned())
                {
                    if self.checked.enums.contains_key(&ename) {
                        let c_ename = c_ident(&ename);
                        let tmp = self.fresh_tmp("var");
                        self.line(&format!("{} {};", c_ename, tmp));
                        self.line(&format!("{}.tag = {}_Tag_{};", tmp, c_ename, name));
                        return tmp;
                    }
                }
                if let Some(fn_name) = self.info().fn_value_refs.get(&expr.span.id).cloned() {
                    let fty = self.expr_type(expr);
                    let tmp = self.fresh_tmp("fn");
                    self.line(&format!("{} {};", c_type(&fty), tmp));
                    self.line(&format!(
                        "{}.call = _kr_wrap_{};",
                        tmp,
                        sanitize_c_ident(&fn_name)
                    ));
                    self.line(&format!("{}.env = NULL;", tmp));
                    return tmp;
                }
                let ty = self.expr_type(expr);
                let c_name = self.lookup_local_c_name(name);
                self.mark_moved_name(&c_name, &ty);
                c_name
            }
            ExprKind::TypeApp { .. } => "((void)0)".to_string(),
            ExprKind::Unary { op, expr: inner } => {
                let inner_c = self.emit_expr(inner);
                match op {
                    UnaryOp::Neg => format!("(-({}))", inner_c),
                    UnaryOp::Not => format!("(!({}))", inner_c),
                }
            }
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    let result = self.emit_condition(left);
                    let invert = if *op == BinaryOp::Or { "!" } else { "" };
                    self.line(&format!("if ({}{}) {{", invert, result));
                    self.indent += 1;
                    let rhs = self.emit_condition(right);
                    self.line(&format!("{} = {};", result, rhs));
                    self.indent -= 1;
                    self.line("}");
                    return result;
                }
                let lty = self.expr_type(left);
                let l_base = peel_ref_type(&lty);
                if matches!(op, BinaryOp::Eq | BinaryOp::NotEq)
                    && matches!(l_base, Type::Str | Type::OwnedString)
                {
                    let l = self.emit_str_like_arg(left);
                    let r = self.emit_str_like_arg(right);
                    if *op == BinaryOp::Eq {
                        format!("krypt_str_eq({}, {})", l, r)
                    } else {
                        format!("(!krypt_str_eq({}, {}))", l, r)
                    }
                } else if matches!(op, BinaryOp::Eq | BinaryOp::NotEq)
                    && matches!(l_base, Type::Enum(_))
                {
                    let l = self.emit_expr_nomove(left);
                    let r = self.emit_expr_nomove(right);
                    let rty = self.expr_type(right);
                    let l_acc = if matches!(lty, Type::Ref { .. }) {
                        "->"
                    } else {
                        "."
                    };
                    let r_acc = if matches!(rty, Type::Ref { .. }) {
                        "->"
                    } else {
                        "."
                    };
                    let cmp_op = if *op == BinaryOp::Eq { "==" } else { "!=" };
                    format!("(({}){}tag {} ({}){}tag)", l, l_acc, cmp_op, r, r_acc)
                } else {
                    let l = self.emit_expr(left);
                    let r = self.emit_expr(right);
                    let op_str = match op {
                        BinaryOp::Add => "+",
                        BinaryOp::Sub => "-",
                        BinaryOp::Mul => "*",
                        BinaryOp::Div => "/",
                        BinaryOp::Rem => "%",
                        BinaryOp::Eq => "==",
                        BinaryOp::NotEq => "!=",
                        BinaryOp::Lt => "<",
                        BinaryOp::LtEq => "<=",
                        BinaryOp::Gt => ">",
                        BinaryOp::GtEq => ">=",
                        BinaryOp::And => "&&",
                        BinaryOp::Or => "||",
                    };
                    format!("(({}) {} ({}))", l, op_str, r)
                }
            }
            ExprKind::Borrow { expr: inner, .. } => {
                if matches!(self.expr_type(expr), Type::Slice(_)) {
                    let vec_ty = self.expr_type(inner);
                    let vec_c = self.emit_expr_nomove(inner);
                    let ptr = if matches!(vec_ty, Type::Ref { .. }) {
                        vec_c
                    } else if matches!(
                        inner.kind,
                        ExprKind::Var(_)
                            | ExprKind::SelfVal
                            | ExprKind::Field { .. }
                            | ExprKind::Deref(_)
                    ) {
                        format!("(&({}))", vec_c)
                    } else {
                        let tmp = self.fresh_tmp("sltmp");
                        self.line(&format!("{} {} = {};", c_type(&vec_ty), tmp, vec_c));
                        self.register_temp_owned(tmp.clone(), vec_ty.clone());
                        format!("(&{})", tmp)
                    };
                    let vname = peel_ref_type(&vec_ty).mangle_c_ident();
                    return format!("krypt_slice_{}({})", vname, ptr);
                }
                let inner_ty = self.expr_type(inner);
                let inner_c = self.emit_expr_nomove(inner);
                if matches!(
                    inner.kind,
                    ExprKind::Var(_)
                        | ExprKind::SelfVal
                        | ExprKind::Field { .. }
                        | ExprKind::Deref(_)
                ) {
                    format!("(&({}))", inner_c)
                } else {
                    let tmp = self.fresh_tmp("reftmp");
                    self.line(&format!("{} {} = {};", c_type(&inner_ty), tmp, inner_c));
                    self.register_temp_owned(tmp.clone(), inner_ty);
                    format!("(&{})", tmp)
                }
            }
            ExprKind::Deref(inner) => {
                let inner_c = self.emit_expr_nomove(inner);
                format!("(*({}))", inner_c)
            }
            ExprKind::Try(inner) => {
                let inner_ty = self.expr_type(inner);
                let val_c = self.emit_expr(inner);
                let tmp = self.fresh_tmp("try");
                self.line(&format!("{} {} = {};", c_type(&inner_ty), tmp, val_c));
                match inner_ty {
                    Type::Result(ok, err) => {
                        self.line(&format!("if (!{}.is_ok) {{", tmp));
                        self.indent += 1;
                        let ret_tmp = self.fresh_tmp("tryret");
                        self.line(&format!("{} {};", c_type(&self.current_return), ret_tmp));
                        self.line(&format!("{}.is_ok = false;", ret_tmp));
                        if *err != Type::Unit {
                            self.line(&format!("{}.data.err = {}.data.err;", ret_tmp, tmp));
                        }
                        self.emit_cleanup(Cleanup::Function);
                        self.line(&format!("return {};", ret_tmp));
                        self.indent -= 1;
                        self.line("}");
                        if *ok == Type::Unit {
                            "((void)0)".to_string()
                        } else {
                            format!("{}.data.ok", tmp)
                        }
                    }
                    Type::Option(inner_val) => {
                        self.line(&format!("if (!{}.is_some) {{", tmp));
                        self.indent += 1;
                        let ret_tmp = self.fresh_tmp("tryret");
                        self.line(&format!("{} {};", c_type(&self.current_return), ret_tmp));
                        self.line(&format!("{}.is_some = false;", ret_tmp));
                        self.emit_cleanup(Cleanup::Function);
                        self.line(&format!("return {};", ret_tmp));
                        self.indent -= 1;
                        self.line("}");
                        if *inner_val == Type::Unit {
                            "((void)0)".to_string()
                        } else {
                            format!("{}.value", tmp)
                        }
                    }
                    _ => "((void)0)".to_string(),
                }
            }
            ExprKind::Index { target, index } => {
                let target_ty = self.expr_type(target);
                let target_c = self.emit_expr_nomove(target);
                let idx_c = self.emit_expr(index);
                let acc = if matches!(target_ty, Type::Ref { .. }) {
                    "->"
                } else {
                    "."
                };
                let ptr_field = match peel_ref_type(&target_ty) {
                    Type::Slice(_) => "ptr",
                    _ => "data",
                };
                let idx_tmp = self.fresh_tmp("idx");
                self.line(&format!("int64_t {} = (int64_t)({});", idx_tmp, idx_c));
                self.line(&format!(
                    "krypt_bounds_check({}, {}{}len);",
                    idx_tmp, target_c, acc
                ));
                format!("{}{}{}[{}]", target_c, acc, ptr_field, idx_tmp)
            }
            ExprKind::Cast { expr: inner, .. } => {
                let to_ty = self.expr_type(expr);
                let inner_c = self.emit_expr(inner);
                format!("(({})({}))", c_type(&to_ty), inner_c)
            }
            ExprKind::Closure { .. } => {
                let fty = self.expr_type(expr);
                let cname = self
                    .info()
                    .closure_ids
                    .get(&expr.span.id)
                    .cloned()
                    .unwrap_or_default();
                let caps = self
                    .checked
                    .closures
                    .iter()
                    .find(|c| c.c_name == cname)
                    .map(|c| c.captures.clone())
                    .unwrap_or_default();
                let tmp = self.fresh_tmp("clos");
                self.line(&format!("{} {};", c_type(&fty), tmp));
                self.line(&format!("{}.call = {};", tmp, cname));
                if caps.is_empty() {
                    self.line(&format!("{}.env = NULL;", tmp));
                } else {
                    let env_tmp = self.fresh_tmp("env");
                    let init_vals: Vec<String> = caps
                        .iter()
                        .map(|(n, _)| self.lookup_local_c_name(n))
                        .collect();
                    self.line(&format!(
                        "_kr_env_{} {} = {{ {} }};",
                        cname,
                        env_tmp,
                        init_vals.join(", ")
                    ));
                    self.line(&format!("{}.env = &{};", tmp, env_tmp));
                }
                tmp
            }
            ExprKind::Spawn(_) => {
                use crate::checker::SpawnCaptureKind;
                let jh_ty = self.expr_type(expr);
                let jname = jh_ty.mangle_c_ident();
                let cname = self
                    .info()
                    .spawn_ids
                    .get(&expr.span.id)
                    .cloned()
                    .unwrap_or_default();
                let caps = self
                    .checked
                    .spawns
                    .iter()
                    .find(|s| s.c_name == cname)
                    .map(|s| s.captures.clone())
                    .unwrap_or_default();
                let jh_tmp = self.fresh_tmp("jh");
                let ctx_tmp = self.fresh_tmp("sctx");
                self.line(&format!(
                    "{} {} = ({})calloc(1, sizeof(KryptJH_{}));",
                    jname, jh_tmp, jname, jname
                ));
                self.line(&format!(
                    "_kr_spawn_ctx_{}* {} = (_kr_spawn_ctx_{}*)malloc(sizeof(_kr_spawn_ctx_{}));",
                    cname, ctx_tmp, cname, cname
                ));
                self.line(&format!("{}->_jh = {};", ctx_tmp, jh_tmp));
                for cap in &caps {
                    let lc = self.lookup_local_c_name(&cap.name);
                    let fc = c_ident(&cap.name);
                    match cap.kind {
                        SpawnCaptureKind::Copy => {
                            self.line(&format!("{}->{} = {};", ctx_tmp, fc, lc));
                        }
                        SpawnCaptureKind::Move => {
                            self.line(&format!("{}->{} = {};", ctx_tmp, fc, lc));
                            self.mark_moved_name(&lc, &cap.ty);
                        }
                        SpawnCaptureKind::SharedRef | SpawnCaptureKind::MutRef => {
                            self.line(&format!("{}->{} = &({});", ctx_tmp, fc, lc));
                        }
                    }
                }
                self.line(&format!(
                    "{}->thread = krypt_thread_create({}, {});",
                    jh_tmp, cname, ctx_tmp
                ));
                jh_tmp
            }
            ExprKind::StructInit { name, fields, .. } => {
                let sname = self
                    .info()
                    .struct_init_names
                    .get(&expr.span.id)
                    .cloned()
                    .unwrap_or_else(|| name.clone());
                let c_sname = c_ident(&sname);
                let tmp = self.fresh_tmp("st");
                self.line(&format!("{} {};", c_sname, tmp));
                for (fname, fval) in fields {
                    let fc = self.emit_expr(fval);
                    self.line(&format!("{}.{} = {};", tmp, c_ident(fname), fc));
                }
                tmp
            }
            ExprKind::Field { object, field } => {
                if let Some(ename) = self.info().enum_variant_types.get(&expr.span.id).cloned() {
                    let c_ename = c_ident(&ename);
                    let tmp = self.fresh_tmp("var");
                    self.line(&format!("{} {};", c_ename, tmp));
                    self.line(&format!("{}.tag = {}_Tag_{};", tmp, c_ename, field));
                    return tmp;
                }
                let obj_ty = self.expr_type(object);
                let obj_c = self.emit_expr_nomove(object);
                let acc = if matches!(obj_ty, Type::Ref { .. } | Type::Box(_)) {
                    "->"
                } else {
                    "."
                };
                format!("{}{}{}", obj_c, acc, c_ident(field))
            }
            ExprKind::Call { callee, args } => self.emit_call(expr, callee, args),
            ExprKind::MethodCall {
                receiver,
                method,
                args,
            } => self.emit_method_call(expr, receiver, method, args),
        }
    }

    pub(super) fn emit_expr_nomove(&mut self, expr: &Expr) -> String {
        match &expr.kind {
            ExprKind::Var(name) => self.lookup_local_c_name(name),
            ExprKind::SelfVal => "self".to_string(),
            _ => self.emit_expr(expr),
        }
    }

    pub(super) fn emit_call(&mut self, full_expr: &Expr, callee: &Expr, args: &[Expr]) -> String {
        if let Some(target) = self.info().call_targets.get(&full_expr.span.id).cloned() {
            match target {
                CallTarget::Direct(cname) => {
                    let arg_strs: Vec<String> = args.iter().map(|a| self.emit_expr(a)).collect();
                    let is_extern = self.checked.fns.get(&cname).map_or(false, |s| s.is_extern);
                    let actual_c = if is_extern { cname } else { c_fn_name(&cname) };
                    return format!("{}({})", actual_c, arg_strs.join(", "));
                }
                CallTarget::FnValue => {
                    let callee_ty = self.expr_type(callee);
                    let callee_c = self.emit_expr(callee);
                    let ftmp = self.fresh_tmp("fnv");
                    self.line(&format!("{} {} = {};", c_type(&callee_ty), ftmp, callee_c));
                    let mut all_args = vec![format!("{}.env", ftmp)];
                    for a in args {
                        all_args.push(self.emit_expr(a));
                    }
                    return format!("{}.call({})", ftmp, all_args.join(", "));
                }
                CallTarget::EnumVariant {
                    enum_name,
                    variant_name,
                } => {
                    let c_ename = c_ident(&enum_name);
                    let tmp = self.fresh_tmp("var");
                    self.line(&format!("{} {};", c_ename, tmp));
                    self.line(&format!("{}.tag = {}_Tag_{};", tmp, c_ename, variant_name));
                    for (i, arg) in args.iter().enumerate() {
                        let ac = self.emit_expr(arg);
                        self.line(&format!(
                            "{}.data.{}.f{} = {};",
                            tmp,
                            c_ident(&variant_name),
                            i,
                            ac
                        ));
                    }
                    return tmp;
                }
                CallTarget::Native(native) => return self.emit_native(native, args),
                CallTarget::Builtin(bname) => {
                    return self.emit_builtin_call(full_expr, &bname, args);
                }
                _ => {}
            }
        }

        let name = match &callee.kind {
            ExprKind::Var(n) => n.clone(),
            _ => return String::new(),
        };
        self.emit_builtin_call(full_expr, &name, args)
    }

    pub(super) fn emit_builtin_call(
        &mut self,
        full_expr: &Expr,
        name: &str,
        args: &[Expr],
    ) -> String {
        match name {
            "println" | "print" => self.emit_format_print("stdout", name == "println", args),
            "assert" => {
                let cond_c = self.emit_expr(&args[0]);
                let msg_c = self.emit_expr(&args[1]);
                format!("krypt_assert({}, {})", cond_c, msg_c)
            }
            "Some" => {
                let ty = self.expr_type(full_expr);
                let cname = ty.mangle_c_ident();
                let val_c = self.emit_expr(&args[0]);
                let tmp = self.fresh_tmp("some");
                self.line(&format!("{} {};", cname, tmp));
                self.line(&format!("{}.is_some = true;", tmp));
                if self.expr_type(&args[0]) != Type::Unit {
                    self.line(&format!("{}.value = {};", tmp, val_c));
                }
                tmp
            }
            "Ok" => {
                let ty = self.expr_type(full_expr);
                let cname = ty.mangle_c_ident();
                let val_c = self.emit_expr(&args[0]);
                let tmp = self.fresh_tmp("ok");
                self.line(&format!("{} {};", cname, tmp));
                self.line(&format!("{}.is_ok = true;", tmp));
                if self.expr_type(&args[0]) != Type::Unit {
                    self.line(&format!("{}.data.ok = {};", tmp, val_c));
                }
                tmp
            }
            "Err" => {
                let ty = self.expr_type(full_expr);
                let cname = ty.mangle_c_ident();
                let val_c = self.emit_expr(&args[0]);
                let tmp = self.fresh_tmp("err");
                self.line(&format!("{} {};", cname, tmp));
                self.line(&format!("{}.is_ok = false;", tmp));
                if self.expr_type(&args[0]) != Type::Unit {
                    self.line(&format!("{}.data.err = {};", tmp, val_c));
                }
                tmp
            }
            _ => "((void)0)".to_string(),
        }
    }

    pub(super) fn emit_method_call(
        &mut self,
        full_expr: &Expr,
        receiver: &Expr,
        _method: &str,
        args: &[Expr],
    ) -> String {
        if let Some(target) = self.info().call_targets.get(&full_expr.span.id).cloned() {
            match target {
                CallTarget::Direct(cname) => {
                    let arg_strs: Vec<String> = args.iter().map(|a| self.emit_expr(a)).collect();
                    let is_extern = self.checked.fns.get(&cname).map_or(false, |s| s.is_extern);
                    let actual_c = if is_extern { cname } else { c_fn_name(&cname) };
                    return format!("{}({})", actual_c, arg_strs.join(", "));
                }
                CallTarget::AssocFn { c_name } => {
                    let arg_strs: Vec<String> = args.iter().map(|a| self.emit_expr(a)).collect();
                    return format!("{}({})", c_name, arg_strs.join(", "));
                }
                CallTarget::EnumVariant {
                    enum_name,
                    variant_name,
                } => {
                    let c_ename = c_ident(&enum_name);
                    let tmp = self.fresh_tmp("var");
                    self.line(&format!("{} {};", c_ename, tmp));
                    self.line(&format!("{}.tag = {}_Tag_{};", tmp, c_ename, variant_name));
                    for (i, arg) in args.iter().enumerate() {
                        let ac = self.emit_expr(arg);
                        self.line(&format!(
                            "{}.data.{}.f{} = {};",
                            tmp,
                            c_ident(&variant_name),
                            i,
                            ac
                        ));
                    }
                    return tmp;
                }
                CallTarget::Method {
                    c_name,
                    receiver: recv_kind,
                } => {
                    let recv_ty = self.expr_type(receiver);
                    let is_ref = matches!(recv_ty, Type::Ref { .. });
                    let self_arg = match recv_kind {
                        ReceiverKind::Value { .. } => {
                            if is_ref {
                                format!("(*({}))", self.emit_expr(receiver))
                            } else {
                                self.emit_expr(receiver)
                            }
                        }
                        ReceiverKind::Ref { .. } => {
                            let rc = self.emit_expr_nomove(receiver);
                            if is_ref {
                                rc
                            } else {
                                format!("(&({}))", rc)
                            }
                        }
                    };
                    let mut all_args = vec![self_arg];
                    for a in args {
                        all_args.push(self.emit_expr(a));
                    }
                    return format!("{}({})", c_name, all_args.join(", "));
                }
                CallTarget::DynMethod { trait_name, method } => {
                    let recv_c = self.emit_expr(receiver);
                    let tmp = self.fresh_tmp("dyn");
                    let tsan = sanitize_c_ident(&trait_name);
                    self.line(&format!("kr_Dyn_{} {} = {};", tsan, tmp, recv_c));
                    let mut all_args = vec![format!("{}.data", tmp)];
                    for a in args {
                        all_args.push(self.emit_expr(a));
                    }
                    return format!(
                        "{}.vtable->{}({})",
                        tmp,
                        c_ident(&method),
                        all_args.join(", ")
                    );
                }
                CallTarget::Native(native) => return self.emit_native(native, args),
                CallTarget::Builtin(bname) => {
                    return self.emit_builtin_method(full_expr, receiver, &bname, args);
                }
                CallTarget::FnValue => {}
            }
        }
        "((void)0)".to_string()
    }

    fn emit_native(&mut self, native: &crate::stdlib::Native, args: &[Expr]) -> String {
        use crate::stdlib::{Implementation, Param};
        match native.implementation {
            Implementation::Stderr { newline } => self.emit_format_print("stderr", newline, args),
            Implementation::Function(symbol, params) => {
                debug_assert_eq!(args.len(), params.len());
                let args: Vec<_> = args
                    .iter()
                    .zip(params)
                    .map(|(arg, param)| match param {
                        Param::Text => self.emit_str_like_arg(arg),
                        Param::TensorRef => self.emit_tensor_ptr_arg(arg),
                        Param::TensorMut | Param::Flag => self.emit_expr(arg),
                        Param::Float => format!("(double)({})", self.emit_expr(arg)),
                        Param::Int => format!("(int64_t)({})", self.emit_expr(arg)),
                    })
                    .collect();
                format!("{}({})", symbol, args.join(", "))
            }
        }
    }

    pub(super) fn emit_builtin_method(
        &mut self,
        full_expr: &Expr,
        receiver: &Expr,
        bname: &str,
        args: &[Expr],
    ) -> String {
        match bname {
            "String.from" => {
                let ac = self.emit_expr(&args[0]);
                return format!("krypt_string_from({})", ac);
            }
            "Vec.new" => {
                let vname = self.expr_type(full_expr).mangle_c_ident();
                return format!("krypt_new_{}()", vname);
            }
            "Box.new" => {
                let bname = self.expr_type(full_expr).mangle_c_ident();
                let ac = self.emit_expr(&args[0]);
                return format!("krypt_new_{}({})", bname, ac);
            }
            "HashMap.new" => {
                let hname = self.expr_type(full_expr).mangle_c_ident();
                return format!("krypt_new_{}()", hname);
            }
            "Channel.new" => {
                let cname = self.expr_type(full_expr).mangle_c_ident();
                return format!("krypt_new_{}()", cname);
            }
            "Mutex.new" => {
                let mname = self.expr_type(full_expr).mangle_c_ident();
                let val_ty = self.expr_type(&args[0]);
                if val_ty == Type::Unit {
                    return format!("krypt_new_{}()", mname);
                }
                let ac = self.emit_expr(&args[0]);
                return format!("krypt_new_{}({})", mname, ac);
            }
            s if s.starts_with("Tensor.") || s.starts_with("DenseModel.") || s == "Tape.new" => {
                if let Some(c) = self.emit_ml_static(full_expr, bname, args) {
                    return c;
                }
            }
            _ => {}
        }

        let recv_ty = self.expr_type(receiver);
        let is_ref = matches!(recv_ty, Type::Ref { .. });
        let base_ty = peel_ref_type(&recv_ty).clone();
        let recv_c = if bname == "Box.into_inner" || bname == "JoinHandle.join" {
            self.emit_expr(receiver)
        } else {
            let raw_recv = self.emit_expr_nomove(receiver);
            let needs_tmp_drop = !is_ref
                && (base_ty == Type::OwnedString
                    || base_ty.needs_drop(&self.checked.structs, &self.checked.enums))
                && (matches!(
                    bname,
                    "len"
                        | "String.as_str"
                        | "Option.is_some"
                        | "Option.is_none"
                        | "Result.is_ok"
                        | "Result.is_err"
                ) || bname.starts_with("Tensor.")
                    || bname.starts_with("DenseModel.")
                    || bname.starts_with("Tape."))
                && !matches!(
                    receiver.kind,
                    ExprKind::Var(_)
                        | ExprKind::SelfVal
                        | ExprKind::Field { .. }
                        | ExprKind::Deref(_)
                );
            if needs_tmp_drop {
                let tmp = self.fresh_tmp("recvtmp");
                self.line(&format!("{} {} = {};", c_type(&base_ty), tmp, raw_recv));
                self.register_temp_owned(tmp.clone(), base_ty.clone());
                tmp
            } else {
                raw_recv
            }
        };
        let ptr_expr = if is_ref {
            recv_c.clone()
        } else {
            format!("(&{})", recv_c)
        };
        let acc = if is_ref { "->" } else { "." };

        match bname {
            "len" => match base_ty {
                Type::Str => format!("((int64_t)strlen({}))", recv_c),
                Type::OwnedString | Type::Vec(_) | Type::Slice(_) | Type::HashMap(_, _) => {
                    format!("{}{}len", recv_c, acc)
                }
                _ => "0".to_string(),
            },
            "is_empty" => format!("({}{}len == 0)", recv_c, acc),
            "str.contains" | "str.starts_with" | "str.ends_with" => {
                let s = self.emit_str_like_arg(receiver);
                let arg_s = self.emit_str_like_arg(&args[0]);
                let c_fn = match bname {
                    "str.contains" => "krypt_str_contains",
                    "str.starts_with" => "krypt_str_starts_with",
                    _ => "krypt_str_ends_with",
                };
                format!("{}({}, {})", c_fn, s, arg_s)
            }
            "str.trim" => {
                let s = self.emit_str_like_arg(receiver);
                format!("krypt_str_trim({})", s)
            }
            "str.split" => {
                let s = self.emit_str_like_arg(receiver);
                let delim = self.emit_str_like_arg(&args[0]);
                format!("krypt_str_split({}, {})", s, delim)
            }
            "HashMap.insert" => {
                let hname = base_ty.mangle_c_ident();
                let kc = self.emit_expr(&args[0]);
                let vc = self.emit_expr(&args[1]);
                format!("krypt_insert_{}({}, {}, {})", hname, ptr_expr, kc, vc)
            }
            "HashMap.get" => {
                let hname = base_ty.mangle_c_ident();
                let kc = self.emit_hashmap_lookup_arg(&base_ty, &args[0]);
                format!("krypt_map_get_{}({}, {})", hname, ptr_expr, kc)
            }
            "HashMap.contains_key" => {
                let hname = base_ty.mangle_c_ident();
                let kc = self.emit_hashmap_lookup_arg(&base_ty, &args[0]);
                format!("krypt_contains_{}({}, {})", hname, ptr_expr, kc)
            }
            "HashMap.remove" => {
                let hname = base_ty.mangle_c_ident();
                let kc = self.emit_hashmap_lookup_arg(&base_ty, &args[0]);
                format!("krypt_map_remove_{}({}, {})", hname, ptr_expr, kc)
            }
            "String.as_str" => format!("((const char*)({}{}data))", recv_c, acc),
            "String.clone" => format!("krypt_string_clone({})", ptr_expr),
            "String.push_str" => {
                let ac = self.emit_expr(&args[0]);
                format!("krypt_string_push_str({}, {})", ptr_expr, ac)
            }
            "Vec.push" => {
                let vname = base_ty.mangle_c_ident();
                let ac = self.emit_expr(&args[0]);
                format!("krypt_push_{}({}, {})", vname, ptr_expr, ac)
            }
            "Vec.pop" => {
                let vname = base_ty.mangle_c_ident();
                format!("krypt_pop_{}({})", vname, ptr_expr)
            }
            "Vec.as_slice" => {
                let vname = base_ty.mangle_c_ident();
                format!("krypt_slice_{}({})", vname, ptr_expr)
            }
            "Vec.clone" => {
                let vname = base_ty.mangle_c_ident();
                format!("krypt_clone_{}({})", vname, ptr_expr)
            }
            "col.map" | "col.filter" | "col.any" | "col.all" | "col.for_each" => {
                let fn_ty = self.expr_type(&args[0]);
                let fn_c = self.emit_expr(&args[0]);
                let ptr_field = match base_ty {
                    Type::Slice(_) => "ptr",
                    _ => "data",
                };
                let ftmp = self.fresh_tmp("hof");
                let srctmp = self.fresh_tmp("src");
                let itmp = self.fresh_tmp("i");
                self.line(&format!("{} {} = {};", c_type(&fn_ty), ftmp, fn_c));
                self.line(&format!("{} {} = {};", c_type(&recv_ty), srctmp, recv_c));
                let drop_temp_src = !matches!(receiver.kind, ExprKind::Var(_) | ExprKind::SelfVal)
                    && matches!(recv_ty, Type::Vec(_));
                let src_drop_call = if drop_temp_src {
                    Some(self.drop_expr_for_type(&recv_ty, &format!("&{}", srctmp)))
                } else {
                    None
                };

                let out = match bname {
                    "col.map" => {
                        let out_ty = self.expr_type(full_expr);
                        let out_vname = out_ty.mangle_c_ident();
                        let res = self.fresh_tmp("mapres");
                        self.line(&format!(
                            "{} {} = krypt_new_{}();",
                            out_vname, res, out_vname
                        ));
                        self.line(&format!(
                            "for (int64_t {} = 0; {} < {}{}len; {}++) {{",
                            itmp, itmp, srctmp, acc, itmp
                        ));
                        self.indent += 1;
                        self.line(&format!(
                            "krypt_push_{}(&{}, {}.call({}.env, {}{}{}[{}]));",
                            out_vname, res, ftmp, ftmp, srctmp, acc, ptr_field, itmp
                        ));
                        self.indent -= 1;
                        self.line("}");
                        res
                    }
                    "col.filter" => {
                        let out_ty = self.expr_type(full_expr);
                        let out_vname = out_ty.mangle_c_ident();
                        let res = self.fresh_tmp("filres");
                        self.line(&format!(
                            "{} {} = krypt_new_{}();",
                            out_vname, res, out_vname
                        ));
                        self.line(&format!(
                            "for (int64_t {} = 0; {} < {}{}len; {}++) {{",
                            itmp, itmp, srctmp, acc, itmp
                        ));
                        self.indent += 1;
                        self.line(&format!(
                            "if ({}.call({}.env, {}{}{}[{}])) krypt_push_{}(&{}, {}{}{}[{}]);",
                            ftmp,
                            ftmp,
                            srctmp,
                            acc,
                            ptr_field,
                            itmp,
                            out_vname,
                            res,
                            srctmp,
                            acc,
                            ptr_field,
                            itmp
                        ));
                        self.indent -= 1;
                        self.line("}");
                        res
                    }
                    "col.any" => {
                        let res = self.fresh_tmp("anyres");
                        self.line(&format!("bool {} = false;", res));
                        self.line(&format!(
                            "for (int64_t {} = 0; {} < {}{}len; {}++) {{",
                            itmp, itmp, srctmp, acc, itmp
                        ));
                        self.indent += 1;
                        self.line(&format!(
                            "if ({}.call({}.env, {}{}{}[{}])) {{ {} = true; break; }}",
                            ftmp, ftmp, srctmp, acc, ptr_field, itmp, res
                        ));
                        self.indent -= 1;
                        self.line("}");
                        res
                    }
                    "col.all" => {
                        let res = self.fresh_tmp("allres");
                        self.line(&format!("bool {} = true;", res));
                        self.line(&format!(
                            "for (int64_t {} = 0; {} < {}{}len; {}++) {{",
                            itmp, itmp, srctmp, acc, itmp
                        ));
                        self.indent += 1;
                        self.line(&format!(
                            "if (!{}.call({}.env, {}{}{}[{}])) {{ {} = false; break; }}",
                            ftmp, ftmp, srctmp, acc, ptr_field, itmp, res
                        ));
                        self.indent -= 1;
                        self.line("}");
                        res
                    }
                    _ => {
                        self.line(&format!(
                            "for (int64_t {} = 0; {} < {}{}len; {}++) {{",
                            itmp, itmp, srctmp, acc, itmp
                        ));
                        self.indent += 1;
                        self.line(&format!(
                            "{}.call({}.env, {}{}{}[{}]);",
                            ftmp, ftmp, srctmp, acc, ptr_field, itmp
                        ));
                        self.indent -= 1;
                        self.line("}");
                        "((void)0)".to_string()
                    }
                };
                if let Some(dcall) = src_drop_call {
                    self.line(&format!("{};", dcall));
                }
                out
            }
            "get" => {
                let tname = base_ty.mangle_c_ident();
                let idx_c = self.emit_expr(&args[0]);
                match base_ty {
                    Type::Vec(_) => format!("krypt_get_{}({}, {})", tname, ptr_expr, idx_c),
                    Type::Slice(_) => {
                        let sl_expr = if is_ref {
                            format!("(*({}))", recv_c)
                        } else {
                            recv_c
                        };
                        format!("krypt_get_{}({}, {})", tname, sl_expr, idx_c)
                    }
                    _ => "((void)0)".to_string(),
                }
            }
            "at" => {
                let tname = base_ty.mangle_c_ident();
                let idx_c = self.emit_expr(&args[0]);
                match base_ty {
                    Type::Vec(_) => {
                        format!("krypt_at_{}({}, (int64_t)({}))", tname, ptr_expr, idx_c)
                    }
                    Type::Slice(_) => {
                        let sl_expr = if is_ref {
                            format!("(*({}))", recv_c)
                        } else {
                            recv_c
                        };
                        format!("krypt_at_{}({}, (int64_t)({}))", tname, sl_expr, idx_c)
                    }
                    _ => "NULL".to_string(),
                }
            }
            "Box.into_inner" => {
                let bname = base_ty.mangle_c_ident();
                let tmp = self.fresh_tmp("boxtmp");
                self.line(&format!("{} {} = {};", c_type(&base_ty), tmp, recv_c));
                format!("krypt_into_{}(&{})", bname, tmp)
            }
            "JoinHandle.join" => {
                let jname = base_ty.mangle_c_ident();
                let tmp = self.fresh_tmp("jhtmp");
                self.line(&format!("{} {} = {};", c_type(&base_ty), tmp, recv_c));
                format!("krypt_join_{}({})", jname, tmp)
            }
            "Channel.send" => {
                let cname = base_ty.mangle_c_ident();
                let cptr = if is_ref {
                    format!("(*({}))", recv_c)
                } else {
                    recv_c
                };
                if matches!(&base_ty, Type::Channel(inner) if **inner == Type::Unit) {
                    format!("krypt_send_{}({})", cname, cptr)
                } else {
                    let ac = self.emit_expr(&args[0]);
                    format!("krypt_send_{}({}, {})", cname, cptr, ac)
                }
            }
            "Channel.recv" => {
                let cname = base_ty.mangle_c_ident();
                let cptr = if is_ref {
                    format!("(*({}))", recv_c)
                } else {
                    recv_c
                };
                format!("krypt_recv_{}({})", cname, cptr)
            }
            "Channel.close" => {
                let cname = base_ty.mangle_c_ident();
                let cptr = if is_ref {
                    format!("(*({}))", recv_c)
                } else {
                    recv_c
                };
                format!("krypt_close_{}({})", cname, cptr)
            }
            "Mutex.with" => {
                let mptr_expr = if is_ref {
                    format!("(*({}))", recv_c)
                } else {
                    recv_c
                };
                let mtmp = self.fresh_tmp("mtx");
                self.line(&format!("{} {} = {};", c_type(&base_ty), mtmp, mptr_expr));
                let fn_ty = self.expr_type(&args[0]);
                let fn_c = self.emit_expr(&args[0]);
                let ftmp = self.fresh_tmp("mfn");
                self.line(&format!("{} {} = {};", c_type(&fn_ty), ftmp, fn_c));
                let ret_ty = self.expr_type(full_expr);
                self.line(&format!("krypt_mutex_lock(&{}->mu);", mtmp));
                if ret_ty == Type::Unit {
                    self.line(&format!("{}.call({}.env, &{}->val);", ftmp, ftmp, mtmp));
                    self.line(&format!("krypt_mutex_unlock(&{}->mu);", mtmp));
                    "((void)0)".to_string()
                } else {
                    let res = self.fresh_tmp("mres");
                    self.line(&format!(
                        "{} {} = {}.call({}.env, &{}->val);",
                        c_type(&ret_ty),
                        res,
                        ftmp,
                        ftmp,
                        mtmp
                    ));
                    self.line(&format!("krypt_mutex_unlock(&{}->mu);", mtmp));
                    res
                }
            }
            "Mutex.get" => {
                let mptr_expr = if is_ref {
                    format!("(*({}))", recv_c)
                } else {
                    recv_c
                };
                let mtmp = self.fresh_tmp("mtx");
                self.line(&format!("{} {} = {};", c_type(&base_ty), mtmp, mptr_expr));
                let out_ty = self.expr_type(full_expr);
                if out_ty == Type::Unit {
                    "((void)0)".to_string()
                } else {
                    let res = self.fresh_tmp("mget");
                    self.line(&format!("krypt_mutex_lock(&{}->mu);", mtmp));
                    self.line(&format!("{} {} = {}->val;", c_type(&out_ty), res, mtmp));
                    self.line(&format!("krypt_mutex_unlock(&{}->mu);", mtmp));
                    res
                }
            }
            "Mutex.set" => {
                let mptr_expr = if is_ref {
                    format!("(*({}))", recv_c)
                } else {
                    recv_c
                };
                let mtmp = self.fresh_tmp("mtx");
                self.line(&format!("{} {} = {};", c_type(&base_ty), mtmp, mptr_expr));
                if let Type::Mutex(inner) = &base_ty {
                    if **inner != Type::Unit {
                        let new_val = self.emit_expr(&args[0]);
                        self.line(&format!("krypt_mutex_lock(&{}->mu);", mtmp));
                        if inner.needs_drop(&self.checked.structs, &self.checked.enums) {
                            let d = self.drop_expr_for_type(inner, &format!("&{}->val", mtmp));
                            self.line(&format!("{};", d));
                        }
                        self.line(&format!("{}->val = {};", mtmp, new_val));
                        self.line(&format!("krypt_mutex_unlock(&{}->mu);", mtmp));
                    }
                }
                "((void)0)".to_string()
            }
            "Option.is_some" => format!("({}{}is_some)", recv_c, acc),
            "Option.is_none" => format!("(!({}{}is_some))", recv_c, acc),
            "Option.unwrap_or" => {
                let tmp = self.fresh_tmp("opt");
                self.line(&format!("{} {} = {};", c_type(&recv_ty), tmp, recv_c));
                let def_c = self.emit_expr(&args[0]);
                if matches!(&base_ty, Type::Option(inner) if **inner == Type::Unit) {
                    format!("({}{}is_some ? ((void)0) : ({}))", tmp, acc, def_c)
                } else {
                    format!(
                        "({}{}is_some ? {}{}value : ({}))",
                        tmp, acc, tmp, acc, def_c
                    )
                }
            }
            "Result.is_ok" => format!("({}{}is_ok)", recv_c, acc),
            "Result.is_err" => format!("(!({}{}is_ok))", recv_c, acc),
            "Result.unwrap_or" => {
                let tmp = self.fresh_tmp("res");
                self.line(&format!("{} {} = {};", c_type(&recv_ty), tmp, recv_c));
                let def_c = self.emit_expr(&args[0]);
                if matches!(&base_ty, Type::Result(ok, _) if **ok == Type::Unit) {
                    format!("({}{}is_ok ? ((void)0) : ({}))", tmp, acc, def_c)
                } else {
                    format!(
                        "({}{}is_ok ? {}{}data.ok : ({}))",
                        tmp, acc, tmp, acc, def_c
                    )
                }
            }
            "ptr.is_null" => format!("(({}) == NULL)", recv_c),
            "ptr.offset" => {
                let ac = self.emit_expr(&args[0]);
                format!("(({}) + ({}))", recv_c, ac)
            }
            _ if bname.starts_with("Tensor.")
                || bname.starts_with("DenseModel.")
                || bname.starts_with("Tape.") =>
            {
                self.emit_ml_method(full_expr, &ptr_expr, bname, args)
            }
            _ => "((void)0)".to_string(),
        }
    }

    pub(super) fn emit_hashmap_lookup_arg(&mut self, map_ty: &Type, arg: &Expr) -> String {
        if let Type::HashMap(k, _) = map_ty {
            if **k == Type::OwnedString {
                return self.emit_str_like_arg(arg);
            }
        }
        let arg_ty = self.expr_type(arg);
        let c_expr = self.emit_expr_nomove(arg);
        if matches!(arg_ty, Type::Ref { .. }) {
            format!("(*({}))", c_expr)
        } else {
            c_expr
        }
    }

    pub(super) fn emit_str_like_arg(&mut self, arg: &Expr) -> String {
        let ty = self.expr_type(arg);
        let c_expr = self.emit_expr_nomove(arg);
        match ty {
            Type::OwnedString => {
                if matches!(
                    arg.kind,
                    ExprKind::Var(_)
                        | ExprKind::SelfVal
                        | ExprKind::Field { .. }
                        | ExprKind::Deref(_)
                ) {
                    format!("krypt_ref_str_data(&({}))", c_expr)
                } else {
                    let tmp = self.fresh_tmp("strtmp");
                    self.line(&format!("KryptString {} = {};", tmp, c_expr));
                    self.register_temp_owned(tmp.clone(), Type::OwnedString);
                    format!("krypt_ref_str_data(&{})", tmp)
                }
            }
            Type::Ref { inner, .. } if *inner == Type::OwnedString => {
                format!("krypt_ref_str_data({})", c_expr)
            }
            Type::Ref { inner, .. } if *inner == Type::Str => format!("(*({}))", c_expr),
            _ => c_expr,
        }
    }

    pub(super) fn emit_printf_spec(&mut self, arg: &Expr) -> (String, String) {
        let ty = self.expr_type(arg);
        let base = peel_ref_type(&ty).clone();
        if base == Type::OwnedString {
            return ("%s".to_string(), self.emit_str_like_arg(arg));
        }
        let expr = self.emit_expr_nomove(arg);
        let is_ref = matches!(ty, Type::Ref { .. });
        let deref = if is_ref {
            format!("(*({}))", expr)
        } else {
            expr
        };
        match base {
            Type::Bool => (
                "%s".to_string(),
                format!("(({}) ? \"true\" : \"false\")", deref),
            ),
            Type::I8 | Type::I16 | Type::I32 => ("%d".to_string(), format!("(int)({})", deref)),
            Type::I64 => ("%\" PRId64 \"".to_string(), deref),
            Type::Isize => (
                "%\" PRIdPTR \"".to_string(),
                format!("(intptr_t)({})", deref),
            ),
            Type::U8 | Type::U16 | Type::U32 => {
                ("%u".to_string(), format!("(unsigned int)({})", deref))
            }
            Type::U64 => ("%\" PRIu64 \"".to_string(), deref),
            Type::Usize => ("%zu".to_string(), deref),
            Type::F32 | Type::F64 => ("%g".to_string(), format!("(double)({})", deref)),
            Type::Str => ("%s".to_string(), deref),
            _ => ("%p".to_string(), "(void*)0".to_string()),
        }
    }

    pub(super) fn emit_format_print(
        &mut self,
        stream: &str,
        newline: bool,
        args: &[Expr],
    ) -> String {
        if args.is_empty() {
            return format!("fprintf({}, \"\\n\")", stream);
        }
        if args.len() == 1 {
            let (fmt, val) = self.emit_printf_spec(&args[0]);
            let suffix = if newline { "\\n" } else { "" };
            return format!("fprintf({}, \"{}{}\", {})", stream, fmt, suffix, val);
        }
        if let ExprKind::Str(fmt_str) = &args[0].kind {
            let mut c_fmt = String::new();
            let mut c_vals = Vec::new();
            let mut arg_idx = 1usize;
            let chars: Vec<char> = fmt_str.chars().collect();
            let mut i = 0;
            while i < chars.len() {
                if chars[i] == '{' && i + 1 < chars.len() && chars[i + 1] == '}' {
                    if let Some(arg) = args.get(arg_idx) {
                        let (spec, val_expr) = self.emit_printf_spec(arg);
                        c_fmt.push_str(&spec);
                        c_vals.push(val_expr);
                        arg_idx += 1;
                    } else {
                        c_fmt.push_str("{}");
                    }
                    i += 2;
                } else {
                    c_fmt.push_str(&escape_printf_char(chars[i]));
                    i += 1;
                }
            }
            if newline {
                c_fmt.push_str("\\n");
            }
            if c_vals.is_empty() {
                return format!("fprintf({}, \"{}\")", stream, c_fmt);
            }
            return format!("fprintf({}, \"{}\", {})", stream, c_fmt, c_vals.join(", "));
        }
        "((void)0)".to_string()
    }
}
