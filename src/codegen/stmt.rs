use crate::types::Type;

use super::*;
use crate::hir::{MatchArm, Stmt, StmtKind};

impl<'a> Codegen<'a> {
    pub(super) fn emit_block(&mut self, stmts: &[Stmt]) {
        self.owned_scopes.push(Vec::new());
        self.var_scopes.push(HashMap::new());
        for stmt in stmts {
            self.emit_stmt(stmt);
        }
        let idx = self.owned_scopes.len() - 1;
        self.emit_drops_for_scope_idx(idx);
        self.var_scopes.pop();
        self.owned_scopes.pop();
    }

    pub(super) fn emit_drops_for_scope_idx(&mut self, scope_idx: usize) {
        if let Some(locals) = self.owned_scopes.get(scope_idx).cloned() {
            for loc in locals.iter().rev() {
                let drop_call = self.drop_expr_for_type(&loc.ty, &format!("&{}", loc.c_name));
                self.line(&format!(
                    "if ({}) {{ {}; {} = false; }}",
                    loc.flag_name, drop_call, loc.flag_name
                ));
            }
        }
    }

    pub(super) fn emit_cleanup(&mut self, cleanup: Cleanup) {
        let len = self.owned_scopes.len();
        let start = match cleanup {
            Cleanup::Function => 0,
            Cleanup::Scopes(count) => len.checked_sub(count).expect("invalid cleanup depth"),
        };
        for idx in (start..len).rev() {
            self.emit_drops_for_scope_idx(idx);
        }
    }

    // Condition temporaries must not survive a loop iteration or leak out
    // of an elif/short-circuit arm that might never execute.
    pub(super) fn emit_condition(&mut self, expr: &Expr) -> String {
        self.owned_scopes.push(Vec::new());
        let value = self.emit_expr(expr);
        let tmp = self.fresh_tmp("condition");
        self.line(&format!("bool {} = {};", tmp, value));
        self.emit_cleanup(Cleanup::Scopes(1));
        self.owned_scopes.pop();
        tmp
    }

    pub(super) fn mark_moved_name(&mut self, c_name: &str, ty: &Type) {
        if !ty.is_copy() {
            for scope in self.owned_scopes.iter_mut().rev() {
                if let Some(loc) = scope.iter_mut().find(|l| l.c_name == c_name) {
                    let flag = loc.flag_name.clone();
                    self.line(&format!("{} = false;", flag));
                    break;
                }
            }
        }
    }

    pub(super) fn emit_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let {
                name, ty, value, ..
            } => {
                let ty = ty.clone();
                let val_c = if let (Type::Slice(_), ExprKind::Borrow { expr: inner, .. }) =
                    (&ty, &value.kind)
                {
                    let vec_ty = self.expr_type(inner);
                    let vec_c = self.emit_expr_nomove(inner);
                    let ptr = if matches!(vec_ty, Type::Ref { .. }) {
                        vec_c
                    } else {
                        format!("(&{})", vec_c)
                    };
                    let vname = peel_ref_type(&vec_ty).mangle_c_ident();
                    format!("krypt_slice_{}({})", vname, ptr)
                } else {
                    self.emit_expr(value)
                };

                if ty == Type::Unit {
                    self.line(&format!("{};", val_c));
                } else {
                    let c_name = self.alloc_local_c_name(name);
                    self.line(&format!("{} {} = {};", c_type(&ty), c_name, val_c));
                    if self.info().drops.owned.contains(&stmt.span.id) {
                        let flag = self.fresh_tmp(&format!("own_{}", sanitize_c_ident(name)));
                        self.line(&format!("bool {} = true;", flag));
                        self.owned_scopes.last_mut().unwrap().push(OwnedLocal {
                            c_name,
                            flag_name: flag,
                            ty,
                        });
                    }
                }
            }
            StmtKind::Assign { target, op, value } => {
                let val_ty = self.expr_type(value);
                let rhs = self.emit_expr(value);
                let op_str = match op {
                    AssignOp::Assign => "=",
                    AssignOp::AddAssign => "+=",
                    AssignOp::SubAssign => "-=",
                    AssignOp::MulAssign => "*=",
                    AssignOp::DivAssign => "/=",
                };
                match target {
                    AssignTarget::Var(name) => {
                        let c_name = self.lookup_local_c_name(name);
                        if *op == AssignOp::Assign {
                            let found = self
                                .owned_scopes
                                .iter()
                                .rev()
                                .find_map(|s| s.iter().find(|l| l.c_name == c_name).cloned());
                            if let Some(loc) = found {
                                let rhs_tmp = self.fresh_tmp("rhs");
                                self.line(&format!("{} {} = {};", c_type(&loc.ty), rhs_tmp, rhs));
                                let drop_call =
                                    self.drop_expr_for_type(&loc.ty, &format!("&{}", c_name));
                                self.line(&format!("if ({}) {{ {}; }}", loc.flag_name, drop_call));
                                self.line(&format!("{} = {};", c_name, rhs_tmp));
                                self.line(&format!("{} = true;", loc.flag_name));
                            } else {
                                self.line(&format!("{} = {};", c_name, rhs));
                            }
                        } else {
                            self.line(&format!("{} {} {};", c_name, op_str, rhs));
                        }
                    }
                    AssignTarget::Deref(name) => {
                        let c_name = self.lookup_local_c_name(name);
                        if *op == AssignOp::Assign
                            && val_ty.needs_drop(&self.checked.structs, &self.checked.enums)
                        {
                            let rhs_tmp = self.fresh_tmp("rhs");
                            self.line(&format!("{} {} = {};", c_type(&val_ty), rhs_tmp, rhs));
                            let drop_call = self.drop_expr_for_type(&val_ty, &c_name);
                            self.line(&format!("{};", drop_call));
                            self.line(&format!("(*{}) = {};", c_name, rhs_tmp));
                        } else {
                            self.line(&format!("(*{}) {} {};", c_name, op_str, rhs));
                        }
                    }
                    AssignTarget::Field { object, field } => {
                        let obj_ty = self.expr_type(object);
                        let obj_c = self.emit_expr_nomove(object);
                        let acc = if matches!(obj_ty, Type::Ref { .. } | Type::Box(_)) {
                            "->"
                        } else {
                            "."
                        };
                        let c_field = c_ident(field);
                        if *op == AssignOp::Assign
                            && val_ty.needs_drop(&self.checked.structs, &self.checked.enums)
                        {
                            let rhs_tmp = self.fresh_tmp("rhs");
                            self.line(&format!("{} {} = {};", c_type(&val_ty), rhs_tmp, rhs));
                            let drop_call = self.drop_expr_for_type(
                                &val_ty,
                                &format!("(&{}{}{})", obj_c, acc, c_field),
                            );
                            self.line(&format!("{};", drop_call));
                            self.line(&format!("{}{}{} = {};", obj_c, acc, c_field, rhs_tmp));
                        } else {
                            self.line(&format!("{}{}{} {} {};", obj_c, acc, c_field, op_str, rhs));
                        }
                    }
                    AssignTarget::Index { target: arr, index } => {
                        let arr_ty = self.expr_type(arr);
                        let arr_c = self.emit_expr_nomove(arr);
                        let idx_c = self.emit_expr(index);
                        let acc = if matches!(arr_ty, Type::Ref { .. }) {
                            "->"
                        } else {
                            "."
                        };
                        let idx_tmp = self.fresh_tmp("idx");
                        if *op == AssignOp::Assign
                            && val_ty.needs_drop(&self.checked.structs, &self.checked.enums)
                        {
                            let rhs_tmp = self.fresh_tmp("rhs");
                            self.line(&format!("{} {} = {};", c_type(&val_ty), rhs_tmp, rhs));
                            self.line(&format!("int64_t {} = (int64_t)({});", idx_tmp, idx_c));
                            self.line(&format!(
                                "krypt_bounds_check({}, {}{}len);",
                                idx_tmp, arr_c, acc
                            ));
                            let drop_call = self.drop_expr_for_type(
                                &val_ty,
                                &format!("(&{}{}data[{}])", arr_c, acc, idx_tmp),
                            );
                            self.line(&format!("{};", drop_call));
                            self.line(&format!("{}{}data[{}] = {};", arr_c, acc, idx_tmp, rhs_tmp));
                        } else {
                            self.line(&format!("int64_t {} = (int64_t)({});", idx_tmp, idx_c));
                            self.line(&format!(
                                "krypt_bounds_check({}, {}{}len);",
                                idx_tmp, arr_c, acc
                            ));
                            self.line(&format!(
                                "{}{}data[{}] {} {};",
                                arr_c, acc, idx_tmp, op_str, rhs
                            ));
                        }
                    }
                }
            }
            StmtKind::Return(expr_opt) => {
                if let Some(expr) = expr_opt {
                    let ty = self.expr_type(expr);
                    let val = self.emit_expr(expr);
                    if ty == Type::Unit {
                        self.line(&format!("{};", val));
                        self.emit_cleanup(self.info().drops.exits[&stmt.span.id]);
                        self.line("return;");
                    } else {
                        let tmp = self.fresh_tmp("ret");
                        self.line(&format!("{} {} = {};", c_type(&ty), tmp, val));
                        self.emit_cleanup(self.info().drops.exits[&stmt.span.id]);
                        self.line(&format!("return {};", tmp));
                    }
                } else {
                    self.emit_cleanup(self.info().drops.exits[&stmt.span.id]);
                    self.line("return;");
                }
            }
            StmtKind::Break => {
                self.emit_cleanup(self.info().drops.exits[&stmt.span.id]);
                self.line("break;");
            }
            StmtKind::Continue => {
                self.emit_cleanup(self.info().drops.exits[&stmt.span.id]);
                self.line("continue;");
            }
            StmtKind::Unsafe { body } => {
                self.line("{ /* unsafe */");
                self.indent += 1;
                self.emit_block(body);
                self.indent -= 1;
                self.line("}");
            }
            StmtKind::Parallel { body } => {
                self.line("{ /* parallel */");
                self.indent += 1;
                self.emit_block(body);
                self.indent -= 1;
                self.line("}");
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (i, (cond, body)) in branches.iter().enumerate() {
                    if i != 0 {
                        self.line("} else {");
                        self.indent += 1;
                    }
                    let cond_c = self.emit_condition(cond);
                    self.line(&format!("if ({}) {{", cond_c));
                    self.indent += 1;
                    self.emit_block(body);
                    self.indent -= 1;
                }
                if let Some(ebody) = else_body {
                    self.line("} else {");
                    self.indent += 1;
                    self.emit_block(ebody);
                    self.indent -= 1;
                }
                self.line("}");
                for _ in 1..branches.len() {
                    self.indent -= 1;
                    self.line("}");
                }
            }
            StmtKind::While { cond, body } => {
                self.line("while (true) {");
                self.indent += 1;
                let cond_c = self.emit_condition(cond);
                self.line(&format!("if (!{}) break;", cond_c));
                self.emit_block(body);
                self.indent -= 1;
                self.line("}");
            }
            StmtKind::For {
                var,
                iter,
                body,
                element,
            } => match iter {
                ForIter::Range {
                    start,
                    end,
                    inclusive,
                } => {
                    let s = self.emit_expr(start);
                    let e = self.emit_expr(end);
                    let end_tmp = self.fresh_tmp("end");
                    let cmp = if *inclusive { "<=" } else { "<" };
                    self.line("{");
                    self.indent += 1;
                    self.var_scopes.push(HashMap::new());
                    let c_var = self.alloc_local_c_name(var);
                    self.line(&format!("int64_t {} = {};", end_tmp, e));
                    self.line(&format!(
                        "for (int64_t {} = {}; {} {} {}; {}++) {{",
                        c_var, s, c_var, cmp, end_tmp, c_var
                    ));
                    self.indent += 1;
                    self.emit_block(body);
                    self.indent -= 1;
                    self.line("}");
                    self.var_scopes.pop();
                    self.indent -= 1;
                    self.line("}");
                }
                ForIter::Expr(col) => {
                    let col_ty = self.expr_type(col);
                    let is_rvalue_vec = !matches!(
                        col.kind,
                        ExprKind::Var(_)
                            | ExprKind::SelfVal
                            | ExprKind::Field { .. }
                            | ExprKind::Deref(_)
                    ) && matches!(col_ty, Type::Vec(_));
                    let col_c = self.emit_expr_nomove(col);
                    let is_ref = matches!(col_ty, Type::Ref { .. });
                    let base = peel_ref_type(&col_ty);
                    let acc = if is_ref { "->" } else { "." };
                    let ptr_field = if matches!(base, Type::Slice(_)) {
                        "ptr"
                    } else {
                        "data"
                    };
                    let idx_tmp = self.fresh_tmp("idx");
                    let col_tmp = self.fresh_tmp("col");
                    self.line("{");
                    self.indent += 1;
                    self.owned_scopes.push(Vec::new());
                    self.var_scopes.push(HashMap::new());
                    self.line(&format!("{} {} = {};", c_type(&col_ty), col_tmp, col_c));
                    if is_rvalue_vec {
                        self.register_temp_owned(col_tmp.clone(), col_ty.clone());
                    }
                    let c_var = self.alloc_local_c_name(var);
                    self.line(&format!(
                        "for (int64_t {} = 0; {} < {}{}len; {}++) {{",
                        idx_tmp, idx_tmp, col_tmp, acc, idx_tmp
                    ));
                    self.indent += 1;
                    self.line(&format!(
                        "{} {} = {}{}{}[{}];",
                        c_type(element),
                        c_var,
                        col_tmp,
                        acc,
                        ptr_field,
                        idx_tmp
                    ));
                    self.emit_block(body);
                    self.indent -= 1;
                    self.line("}");
                    let col_scope_idx = self.owned_scopes.len() - 1;
                    self.emit_drops_for_scope_idx(col_scope_idx);
                    self.var_scopes.pop();
                    self.owned_scopes.pop();
                    self.indent -= 1;
                    self.line("}");
                }
            },
            StmtKind::Match {
                scrutinee,
                arms,
                exhaustive,
            } => {
                self.emit_match(scrutinee, arms, *exhaustive);
            }
            StmtKind::Expr(expr) => {
                let c = self.emit_expr(expr);
                if matches!(expr.kind, ExprKind::Spawn(_)) {
                    let ty = self.expr_type(expr);
                    let tmp = self.fresh_tmp("sp");
                    self.line(&format!("{} {} = {};", c_type(&ty), tmp, c));
                    self.register_temp_owned(tmp, ty);
                } else if self.info().drops.owned.contains(&stmt.span.id) {
                    let ty = self.expr_type(expr);
                    let tmp = self.fresh_tmp("discard");
                    self.line(&format!("{} {} = {};", c_type(&ty), tmp, c));
                    let drop_call = self.drop_expr_for_type(&ty, &format!("&{}", tmp));
                    self.line(&format!("{};", drop_call));
                } else if !c.is_empty() {
                    self.line(&format!("{};", c));
                }
            }
        }
    }

    pub(super) fn emit_match(&mut self, scrutinee: &Expr, arms: &[MatchArm], exhaustive: bool) {
        let scrut_ty = self.expr_type(scrutinee);
        let is_rvalue_owned = !matches!(
            scrutinee.kind,
            ExprKind::Var(_) | ExprKind::SelfVal | ExprKind::Field { .. } | ExprKind::Deref(_)
        ) && !matches!(scrut_ty, Type::Ref { .. })
            && scrut_ty.needs_drop(&self.checked.structs, &self.checked.enums);
        let scrut_c = self.emit_expr_nomove(scrutinee);
        let tmp = self.fresh_tmp("match");
        self.line("{");
        self.indent += 1;
        self.owned_scopes.push(Vec::new());
        let is_ref = matches!(scrut_ty, Type::Ref { .. });
        let base_ty = peel_ref_type(&scrut_ty).clone();
        self.line(&format!("{} {} = {};", c_type(&scrut_ty), tmp, scrut_c));
        if is_rvalue_owned {
            self.register_temp_owned(tmp.clone(), scrut_ty.clone());
        }
        let acc = if is_ref { "->" } else { "." };

        for (i, arm) in arms.iter().enumerate() {
            let cond = self.pattern_condition(&tmp, acc, &base_ty, &arm.pattern);
            let is_catch_all =
                matches!(arm.pattern, Pattern::Wildcard) || (i + 1 == arms.len() && exhaustive);
            if i == 0 {
                self.line(&format!("if ({}) {{", cond));
            } else if is_catch_all {
                self.line("} else {");
            } else {
                self.line(&format!("}} else if ({}) {{", cond));
            }
            self.indent += 1;
            self.owned_scopes.push(Vec::new());
            self.var_scopes.push(HashMap::new());
            self.emit_pattern_bindings(&tmp, acc, &base_ty, &arm.pattern);
            for s in &arm.body {
                self.emit_stmt(s);
            }
            let idx = self.owned_scopes.len() - 1;
            self.emit_drops_for_scope_idx(idx);
            self.var_scopes.pop();
            self.owned_scopes.pop();
            self.indent -= 1;
        }
        self.line("}");
        let match_scope_idx = self.owned_scopes.len() - 1;
        self.emit_drops_for_scope_idx(match_scope_idx);
        self.owned_scopes.pop();
        self.indent -= 1;
        self.line("}");
    }

    pub(super) fn pattern_condition(
        &self,
        scrut_var: &str,
        acc: &str,
        base_ty: &Type,
        pat: &Pattern,
    ) -> String {
        let deref_scrut = if acc == "->" {
            format!("(*{})", scrut_var)
        } else {
            scrut_var.to_string()
        };
        match pat {
            Pattern::Wildcard => "true".to_string(),
            Pattern::Int(v) => format!("{} == {}LL", deref_scrut, v),
            Pattern::Bool(b) => format!("{} == {}", deref_scrut, b),
            Pattern::Str(s) => {
                if *base_ty == Type::OwnedString {
                    format!(
                        "krypt_str_eq({}{}data, {})",
                        scrut_var,
                        acc,
                        c_string_literal(s)
                    )
                } else {
                    format!("krypt_str_eq({}, {})", deref_scrut, c_string_literal(s))
                }
            }
            Pattern::Ident(name) => {
                if name == "None" {
                    format!("!({}{}is_some)", scrut_var, acc)
                } else if let Type::Enum(ename) = base_ty {
                    if self
                        .checked
                        .enums
                        .get(ename)
                        .map_or(false, |e| e.variants.iter().any(|v| &v.name == name))
                    {
                        format!("{}{}tag == {}_Tag_{}", scrut_var, acc, c_ident(ename), name)
                    } else {
                        "true".to_string()
                    }
                } else {
                    "true".to_string()
                }
            }
            Pattern::Variant { name, .. } => match (name.as_str(), base_ty) {
                ("Some", Type::Option(_)) => format!("{}{}is_some", scrut_var, acc),
                ("Ok", Type::Result(_, _)) => format!("{}{}is_ok", scrut_var, acc),
                ("Err", Type::Result(_, _)) => format!("!({}{}is_ok)", scrut_var, acc),
                (_, Type::Enum(ename)) => {
                    format!("{}{}tag == {}_Tag_{}", scrut_var, acc, c_ident(ename), name)
                }
                _ => "false".to_string(),
            },
        }
    }

    pub(super) fn emit_pattern_bindings(
        &mut self,
        scrut_var: &str,
        acc: &str,
        base_ty: &Type,
        pat: &Pattern,
    ) {
        match pat {
            Pattern::Ident(name) => {
                let is_variant = name == "None"
                    || matches!(base_ty, Type::Enum(ename) if self.checked.enums.get(ename).map_or(false, |e| e.variants.iter().any(|v| &v.name == name)));
                if !is_variant {
                    let val_expr = if acc == "->" {
                        format!("(*{})", scrut_var)
                    } else {
                        scrut_var.to_string()
                    };
                    let c_name = self.alloc_local_c_name(name);
                    self.line(&format!("{} {} = {};", c_type(base_ty), c_name, val_expr));
                }
            }
            Pattern::Variant { name, bindings } => match (name.as_str(), base_ty) {
                ("Some", Type::Option(inner)) => {
                    if let Some(b) = bindings.first() {
                        if b != "_" && **inner != Type::Unit {
                            let cb = self.alloc_local_c_name(b);
                            self.line(&format!(
                                "{} {} = {}{}value;",
                                c_type(inner),
                                cb,
                                scrut_var,
                                acc
                            ));
                        }
                    }
                }
                ("Ok", Type::Result(ok, _)) => {
                    if let Some(b) = bindings.first() {
                        if b != "_" && **ok != Type::Unit {
                            let cb = self.alloc_local_c_name(b);
                            self.line(&format!(
                                "{} {} = {}{}data.ok;",
                                c_type(ok),
                                cb,
                                scrut_var,
                                acc
                            ));
                        }
                    }
                }
                ("Err", Type::Result(_, err)) => {
                    if let Some(b) = bindings.first() {
                        if b != "_" && **err != Type::Unit {
                            let cb = self.alloc_local_c_name(b);
                            self.line(&format!(
                                "{} {} = {}{}data.err;",
                                c_type(err),
                                cb,
                                scrut_var,
                                acc
                            ));
                        }
                    }
                }
                (_, Type::Enum(ename)) => {
                    if let Some(einfo) = self.checked.enums.get(ename) {
                        if let Some(variant) = einfo.variants.iter().find(|v| &v.name == name) {
                            for (i, (b, fty)) in
                                bindings.iter().zip(variant.fields.iter()).enumerate()
                            {
                                if b != "_" {
                                    let cb = self.alloc_local_c_name(b);
                                    self.line(&format!(
                                        "{} {} = {}{}data.{}.f{};",
                                        c_type(fty),
                                        cb,
                                        scrut_var,
                                        acc,
                                        c_ident(name),
                                        i
                                    ));
                                }
                            }
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}
