use crate::checker::MonoFn;
use crate::types::{sanitize_c_ident, Type};

use super::*;

impl<'a> Codegen<'a> {
    pub(super) fn emit_dyn_vtables(&mut self) {
        for ((trait_name, type_key), concrete_ty) in &self.checked.dyn_vtable_impls {
            let Some(methods) = self.checked.dyn_traits.get(trait_name) else {
                continue;
            };
            let tsan = sanitize_c_ident(trait_name);
            let ksan = sanitize_c_ident(type_key);
            let concrete_c = c_type(concrete_ty);

            let mut vt_fields = Vec::new();
            for m in methods {
                let thunk_name = format!("_kr_dyn_thunk_{}_{}_{}", tsan, ksan, m.name);
                let target_fn = format!("kr_m_{}_{}", ksan, m.name);
                let mut sig_parts = vec!["void* _self".to_string()];
                let mut call_args = if m.receiver_mut {
                    vec![format!("({}*)_self", concrete_c)]
                } else {
                    vec![format!("(const {}*)_self", concrete_c)]
                };
                for (i, p) in m.params.iter().enumerate() {
                    let pname = format!("_p{}", i);
                    sig_parts.push(format!("{} {}", c_type(p), pname));
                    call_args.push(pname);
                }
                self.line(&format!(
                    "static {} {}({}) {{",
                    c_type(&m.return_type),
                    thunk_name,
                    sig_parts.join(", ")
                ));
                self.indent += 1;
                if m.return_type == Type::Unit {
                    self.line(&format!("{}({});", target_fn, call_args.join(", ")));
                } else {
                    self.line(&format!("return {}({});", target_fn, call_args.join(", ")));
                }
                self.indent -= 1;
                self.line("}");
                self.line("");
                vt_fields.push(thunk_name);
            }

            let init_list = if vt_fields.is_empty() {
                "0".to_string()
            } else {
                vt_fields.join(", ")
            };
            self.line(&format!(
                "static const VTable_{} _kr_vt_{}_{} = {{ {} }};",
                tsan, tsan, ksan, init_list
            ));
            self.line("");
        }
    }

    pub(super) fn emit_fns(&mut self) {
        self.emit_dyn_vtables();

        for (fname, fty) in &self.checked.fn_wrappers {
            if let Type::Fn { params, ret } = fty {
                let target_c = c_fn_name(fname);
                let mut sig_parts = vec!["void* _env".to_string()];
                let mut call_args = Vec::new();
                for (i, p) in params.iter().enumerate() {
                    sig_parts.push(format!("{} _a{}", c_type(p), i));
                    call_args.push(format!("_a{}", i));
                }
                self.line(&format!(
                    "static {} _kr_wrap_{}({}) {{",
                    c_type(ret),
                    sanitize_c_ident(fname),
                    sig_parts.join(", ")
                ));
                self.indent += 1;
                self.line("(void)_env;");
                if *ret.as_ref() == Type::Unit {
                    self.line(&format!("{}({});", target_c, call_args.join(", ")));
                } else {
                    self.line(&format!("return {}({});", target_c, call_args.join(", ")));
                }
                self.indent -= 1;
                self.line("}");
                self.line("");
            }
        }

        for clos in &self.checked.closures {
            self.emit_closure_def(clos);
        }

        for sp in &self.checked.spawns {
            self.emit_spawn_def(sp);
        }

        for mf in &self.checked.mono_fns {
            self.emit_mono_fn(mf);
        }
    }

    pub(super) fn emit_spawn_def(&mut self, sp: &crate::checker::SpawnDef) {
        use crate::checker::SpawnCaptureKind;
        let jname = Type::JoinHandle(Box::new(sp.result_ty.clone())).mangle_c_ident();

        self.line("typedef struct {");
        self.indent += 1;
        self.line(&format!("{} _jh;", jname));
        for cap in &sp.captures {
            let field_ty = match cap.kind {
                SpawnCaptureKind::Copy | SpawnCaptureKind::Move => c_type(&cap.ty),
                SpawnCaptureKind::SharedRef => format!("const {}*", c_type(&cap.ty)),
                SpawnCaptureKind::MutRef => format!("{}*", c_type(&cap.ty)),
            };
            self.line(&format!("{} {};", field_ty, c_ident(&cap.name)));
        }
        self.indent -= 1;
        self.line(&format!("}} _kr_spawn_ctx_{};", sp.c_name));
        self.line("");

        let saved_var_scopes = std::mem::take(&mut self.var_scopes);
        let saved_scopes = std::mem::take(&mut self.owned_scopes);
        let saved_loops = std::mem::take(&mut self.loop_scope_depths);
        let saved_info = std::mem::replace(&mut self.cur_info, sp.info.clone());
        let saved_ret = std::mem::replace(&mut self.current_return, sp.result_ty.clone());

        self.var_scopes.push(HashMap::new());
        self.owned_scopes.push(Vec::new());

        self.line(&format!(
            "static KRYPT_THREAD_RET {}(void* _arg) {{",
            sp.c_name
        ));
        self.indent += 1;
        self.line(&format!(
            "_kr_spawn_ctx_{}* _kr_ctx = (_kr_spawn_ctx_{}*)_arg;",
            sp.c_name, sp.c_name
        ));
        self.line(&format!("{} _kr_jh = _kr_ctx->_jh;", jname));

        for cap in &sp.captures {
            let fname = c_ident(&cap.name);
            match cap.kind {
                SpawnCaptureKind::Copy => {
                    let cc = self.alloc_local_c_name(&cap.name);
                    self.line(&format!("{} {} = _kr_ctx->{};", c_type(&cap.ty), cc, fname));
                }
                SpawnCaptureKind::Move => {
                    let cc = self.alloc_local_c_name(&cap.name);
                    self.line(&format!("{} {} = _kr_ctx->{};", c_type(&cap.ty), cc, fname));
                    if cap
                        .ty
                        .needs_drop(&self.checked.structs, &self.checked.enums)
                    {
                        let flag = self.fresh_tmp(&format!("own_{}", cap.name));
                        self.line(&format!("bool {} = true;", flag));
                        self.owned_scopes[0].push(OwnedLocal {
                            c_name: cc,
                            flag_name: flag,
                            ty: cap.ty.clone(),
                        });
                    }
                }
                SpawnCaptureKind::SharedRef | SpawnCaptureKind::MutRef => {
                    if let Some(scope) = self.var_scopes.last_mut() {
                        scope.insert(cap.name.clone(), format!("(*(_kr_ctx->{}))", fname));
                    }
                }
            }
        }

        let body_c = self.emit_expr(&sp.expr);
        if sp.result_ty == Type::Unit {
            if !body_c.is_empty() {
                self.line(&format!("{};", body_c));
            }
            self.emit_drops_for_scope_idx(0);
        } else {
            let res_tmp = self.fresh_tmp("sres");
            self.line(&format!(
                "{} {} = {};",
                c_type(&sp.result_ty),
                res_tmp,
                body_c
            ));
            self.emit_drops_for_scope_idx(0);
            self.line(&format!("_kr_jh->result = {};", res_tmp));
        }
        self.line("free(_kr_ctx);");
        self.line("KRYPT_THREAD_DONE;");

        self.indent -= 1;
        self.line("}");
        self.line("");

        self.cur_info = saved_info;
        self.current_return = saved_ret;
        self.loop_scope_depths = saved_loops;
        self.owned_scopes = saved_scopes;
        self.var_scopes = saved_var_scopes;
    }

    pub(super) fn emit_closure_def(&mut self, clos: &crate::checker::ClosureDef) {
        if !clos.captures.is_empty() {
            self.line("typedef struct {");
            self.indent += 1;
            for (cname, cty) in &clos.captures {
                self.line(&format!("{} {};", c_type(cty), c_ident(cname)));
            }
            self.indent -= 1;
            self.line(&format!("}} _kr_env_{};", clos.c_name));
            self.line("");
        }

        let saved_var_scopes = std::mem::take(&mut self.var_scopes);
        self.var_scopes.push(HashMap::new());

        let mut sig_parts = vec!["void* _env".to_string()];
        let mut param_c_names = Vec::new();
        for (pname, pty) in &clos.params {
            let cp = self.alloc_local_c_name(pname);
            sig_parts.push(format!("{} {}", c_type(pty), cp));
            param_c_names.push(cp);
        }
        self.line(&format!(
            "static {} {}({}) {{",
            c_type(&clos.return_type),
            clos.c_name,
            sig_parts.join(", ")
        ));
        self.indent += 1;
        if clos.captures.is_empty() {
            self.line("(void)_env;");
        } else {
            self.line(&format!(
                "_kr_env_{}* _kr_caps = (_kr_env_{}*)_env;",
                clos.c_name, clos.c_name
            ));
            for (cname, cty) in &clos.captures {
                if !clos.params.iter().any(|(pn, _)| pn == cname) {
                    let cc = self.alloc_local_c_name(cname);
                    self.line(&format!(
                        "{} {} = _kr_caps->{};",
                        c_type(cty),
                        cc,
                        c_ident(cname)
                    ));
                }
            }
        }

        let saved_info = std::mem::replace(&mut self.cur_info, clos.info.clone());
        let saved_ret = std::mem::replace(&mut self.current_return, clos.return_type.clone());
        let saved_scopes = std::mem::take(&mut self.owned_scopes);
        let saved_loops = std::mem::take(&mut self.loop_scope_depths);
        self.owned_scopes.push(Vec::new());

        let body_c = self.emit_expr(&clos.body);
        if clos.return_type == Type::Unit {
            if !body_c.is_empty() {
                self.line(&format!("{};", body_c));
            }
            self.emit_drops_for_scope_idx(0);
        } else {
            let tmp = self.fresh_tmp("cret");
            self.line(&format!(
                "{} {} = {};",
                c_type(&clos.return_type),
                tmp,
                body_c
            ));
            self.emit_drops_for_scope_idx(0);
            self.line(&format!("return {};", tmp));
        }

        self.loop_scope_depths = saved_loops;
        self.owned_scopes = saved_scopes;
        self.var_scopes = saved_var_scopes;
        self.cur_info = saved_info;
        self.current_return = saved_ret;
        self.indent -= 1;
        self.line("}");
        self.line("");
    }

    pub(super) fn emit_mono_fn(&mut self, mf: &MonoFn) {
        self.cur_info = mf.info.clone();
        self.current_return = mf.sig.return_type.clone();
        self.line(&format!("{} {{", mono_fn_signature_c(mf)));
        self.indent += 1;
        self.owned_scopes.clear();
        self.owned_scopes.push(Vec::new());
        self.var_scopes.clear();
        self.var_scopes.push(HashMap::new());
        self.loop_scope_depths.clear();

        if let (Some(ReceiverKind::Value { .. }), Some(st)) = (mf.receiver, &mf.self_ty) {
            self.var_scopes
                .last_mut()
                .unwrap()
                .insert("self".to_string(), "self".to_string());
            if st.needs_drop(&self.checked.structs, &self.checked.enums) {
                let flag = "_kr_own_self".to_string();
                self.line(&format!("bool {} = true;", flag));
                self.owned_scopes.last_mut().unwrap().push(OwnedLocal {
                    c_name: "self".to_string(),
                    flag_name: flag,
                    ty: st.clone(),
                });
            }
        } else if mf.receiver.is_some() {
            self.var_scopes
                .last_mut()
                .unwrap()
                .insert("self".to_string(), "self".to_string());
        }

        for (pname, pty) in &mf.sig.params {
            let cp = self.alloc_local_c_name(pname);
            if pty.needs_drop(&self.checked.structs, &self.checked.enums) {
                let flag = self.fresh_tmp(&format!("own_{}", sanitize_c_ident(pname)));
                self.line(&format!("bool {} = true;", flag));
                self.owned_scopes.last_mut().unwrap().push(OwnedLocal {
                    c_name: cp,
                    flag_name: flag,
                    ty: pty.clone(),
                });
            }
        }

        for stmt in &mf.body {
            self.emit_stmt(stmt);
        }

        self.emit_drops_for_scope_idx(0);
        self.owned_scopes.pop();
        self.var_scopes.pop();
        self.indent -= 1;
        self.line("}");
        self.line("");
    }

    pub(super) fn emit_c_main(&mut self) {
        if let Some(sig) = self.checked.fns.get("main") {
            let has_main = self.checked.mono_fns.iter().any(|mf| mf.c_name == "main");
            if has_main {
                self.line("int main(int argc, char** argv) {");
                self.indent += 1;
                self.line("krypt_argc = argc;");
                self.line("krypt_argv = argv;");
                match &sig.return_type {
                    Type::Unit => {
                        self.line("krypt_main();");
                        self.line("return 0;");
                    }
                    Type::Result(ok, err) => {
                        let tmp = "_kr_main_res";
                        self.line(&format!(
                            "{} {} = krypt_main();",
                            c_type(&sig.return_type),
                            tmp
                        ));
                        self.line(&format!("if (!{}.is_ok) {{", tmp));
                        self.indent += 1;
                        if **err == Type::OwnedString {
                            self.line(&format!(
                                "fprintf(stderr, \"Error: %s\\n\", {}.data.err.data ? {}.data.err.data : \"\");",
                                tmp, tmp
                            ));
                            self.line(&format!("krypt_string_drop(&{}.data.err);", tmp));
                        } else {
                            self.line(&format!(
                                "fprintf(stderr, \"Error: %s\\n\", {}.data.err);",
                                tmp
                            ));
                        }
                        self.line("return 1;");
                        self.indent -= 1;
                        self.line("}");
                        if **ok == Type::Unit {
                            self.line("return 0;");
                        } else {
                            self.line(&format!("return (int){}.data.ok;", tmp));
                        }
                    }
                    _ => {
                        self.line("return (int)krypt_main();");
                    }
                }
                self.indent -= 1;
                self.line("}");
            }
        }
    }

    pub(super) fn emit_c_test_runner(&mut self) {
        self.line("int main(int argc, char** argv) {");
        self.indent += 1;
        self.line("krypt_argc = argc;");
        self.line("krypt_argv = argv;");
        self.line("int _kr_passed = 0;");
        self.line("int _kr_failed = 0;");
        let count = self.checked.test_fns.len();
        self.line(&format!("printf(\"running {} test(s)\\n\");", count));

        for tname in self.checked.test_fns.clone() {
            let cname = c_fn_name(&tname);
            self.line(&format!("printf(\"test {} ... \");", tname));
            self.line("fflush(stdout);");
            if let Some(sig) = self.checked.fns.get(&tname) {
                match &sig.return_type {
                    Type::Unit => {
                        self.line(&format!("{}();", cname));
                        self.line("printf(\"ok\\n\");");
                        self.line("_kr_passed++;");
                    }
                    Type::Result(_, err) => {
                        let tmp = self.fresh_tmp("tres");
                        self.line(&format!(
                            "{} {} = {}();",
                            c_type(&sig.return_type),
                            tmp,
                            cname
                        ));
                        self.line(&format!("if ({}.is_ok) {{", tmp));
                        self.indent += 1;
                        self.line("printf(\"ok\\n\");");
                        self.line("_kr_passed++;");
                        self.indent -= 1;
                        self.line("} else {");
                        self.indent += 1;
                        if **err == Type::OwnedString {
                            self.line(&format!(
                                "printf(\"FAILED: %s\\n\", {}.data.err.data ? {}.data.err.data : \"\");",
                                tmp, tmp
                            ));
                            self.line(&format!("krypt_string_drop(&{}.data.err);", tmp));
                        } else {
                            self.line(&format!("printf(\"FAILED: %s\\n\", {}.data.err);", tmp));
                        }
                        self.line("_kr_failed++;");
                        self.indent -= 1;
                        self.line("}");
                    }
                    _ => {}
                }
            }
        }

        self.line("printf(\"\\ntest result: %s. %d passed; %d failed\\n\", _kr_failed == 0 ? \"ok\" : \"FAILED\", _kr_passed, _kr_failed);");
        self.line("return _kr_failed == 0 ? 0 : 1;");
        self.indent -= 1;
        self.line("}");
    }
}
