use crate::types::Type;

use super::*;

impl<'a> Codegen<'a> {
    pub(super) fn emit_tensor_ptr_arg(&mut self, arg: &Expr) -> String {
        let ty = self.expr_type(arg);
        let c_expr = self.emit_expr_nomove(arg);
        if matches!(ty, Type::Ref { .. }) {
            c_expr
        } else if matches!(
            arg.kind,
            ExprKind::Var(_) | ExprKind::SelfVal | ExprKind::Field { .. } | ExprKind::Deref(_)
        ) {
            format!("(&({}))", c_expr)
        } else {
            let tmp = self.fresh_tmp("ttmp");
            self.line(&format!("KryptTensor {} = {};", tmp, c_expr));
            self.register_temp_owned(tmp.clone(), Type::Tensor);
            format!("(&{})", tmp)
        }
    }

    pub(super) fn emit_tensor_vec_ptr_arg(&mut self, arg: &Expr) -> String {
        let ty = self.expr_type(arg);
        let c_expr = self.emit_expr_nomove(arg);
        if matches!(ty, Type::Ref { .. }) {
            c_expr
        } else if matches!(
            arg.kind,
            ExprKind::Var(_) | ExprKind::SelfVal | ExprKind::Field { .. } | ExprKind::Deref(_)
        ) {
            format!("(&({}))", c_expr)
        } else {
            let vty = ty;
            let tmp = self.fresh_tmp("vtmp");
            self.line(&format!("{} {} = {};", c_type(&vty), tmp, c_expr));
            self.register_temp_owned(tmp.clone(), vty);
            format!("(&{})", tmp)
        }
    }

    pub(super) fn emit_ml_static(
        &mut self,
        _full_expr: &Expr,
        bname: &str,
        args: &[Expr],
    ) -> Option<String> {
        let is_f32 = bname.ends_with("_f32");
        match bname {
            "Tensor.zeros" | "Tensor.ones" | "Tensor.zeros_f32" | "Tensor.ones_f32" => {
                let r = self.emit_expr(&args[0]);
                let c = self.emit_expr(&args[1]);
                let init = if bname.starts_with("Tensor.ones") {
                    "ones"
                } else {
                    "alloc"
                };
                Some(format!(
                    "krypt_tensor_{init}((int64_t)({r}), (int64_t)({c}), {is_f32})"
                ))
            }
            "Tensor.eye" | "Tensor.eye_f32" => {
                let n = self.emit_expr(&args[0]);
                Some(format!("krypt_tensor_eye((int64_t)({n}), {is_f32})"))
            }
            "Tensor.from_vec" | "Tensor.from_vec_f32" => {
                let suffix = if is_f32 { "_f32" } else { "" };
                let r = self.emit_expr(&args[0]);
                let c = self.emit_expr(&args[1]);
                let v = self.emit_tensor_vec_ptr_arg(&args[2]);
                Some(format!(
                    "krypt_tensor_from_vec{suffix}((int64_t)({}), (int64_t)({}), {})",
                    r, c, v
                ))
            }
            "Tensor.uniform" | "Tensor.uniform_f32" => {
                let r = self.emit_expr(&args[0]);
                let c = self.emit_expr(&args[1]);
                let lo = self.emit_expr(&args[2]);
                let hi = self.emit_expr(&args[3]);
                let seed = self.emit_expr(&args[4]);
                Some(format!(
                    "krypt_tensor_uniform((int64_t)({}), (int64_t)({}), (double)({}), (double)({}), (int64_t)({}), {is_f32})",
                    r, c, lo, hi, seed
                ))
            }
            "Tensor.randn" | "Tensor.randn_f32" => {
                let r = self.emit_expr(&args[0]);
                let c = self.emit_expr(&args[1]);
                let seed = self.emit_expr(&args[2]);
                Some(format!(
                    "krypt_tensor_randn((int64_t)({}), (int64_t)({}), (int64_t)({}), {is_f32})",
                    r, c, seed
                ))
            }
            "Tensor.load" => {
                let p = self.emit_str_like_arg(&args[0]);
                Some(format!("krypt_tensor_load({})", p))
            }
            "DenseModel.new" => Some("((KryptDenseModel){0})".to_string()),
            "DenseModel.load" => {
                let path = self.emit_str_like_arg(&args[0]);
                Some(format!("krypt_model_load({path})"))
            }
            "Tape.new" => Some("krypt_tape_new()".to_string()),
            _ => None,
        }
    }

    pub(super) fn emit_ml_method(
        &mut self,
        _full_expr: &Expr,
        ptr_expr: &str,
        bname: &str,
        args: &[Expr],
    ) -> String {
        match bname {
            "Tensor.rows" => format!("(({})->rows)", ptr_expr),
            "Tensor.cols" => format!("(({})->cols)", ptr_expr),
            "Tensor.len" => format!("(({})->len)", ptr_expr),
            "Tensor.at" => {
                let r = self.emit_expr(&args[0]);
                let c = self.emit_expr(&args[1]);
                format!(
                    "krypt_tensor_at({}, (int64_t)({}), (int64_t)({}))",
                    ptr_expr, r, c
                )
            }
            "Tensor.set" => {
                let r = self.emit_expr(&args[0]);
                let c = self.emit_expr(&args[1]);
                let v = self.emit_expr(&args[2]);
                format!(
                    "krypt_tensor_set({}, (int64_t)({}), (int64_t)({}), (double)({}))",
                    ptr_expr, r, c, v
                )
            }
            "Tensor.is_f32" => format!("(({})->is_f32)", ptr_expr),
            "Tensor.to_f32" | "Tensor.to_f64" => {
                format!(
                    "krypt_tensor_cast({}, {})",
                    ptr_expr,
                    bname == "Tensor.to_f32"
                )
            }
            "Tensor.clone" => format!("krypt_tensor_clone({})", ptr_expr),
            "Tensor.transpose" => format!("krypt_tensor_transpose({})", ptr_expr),
            "Tensor.batch_count" => {
                let size = self.emit_expr(&args[0]);
                format!(
                    "krypt_tensor_batch_count({}, (int64_t)({}))",
                    ptr_expr, size
                )
            }
            "Tensor.batch" => {
                let index = self.emit_expr(&args[0]);
                let size = self.emit_expr(&args[1]);
                format!(
                    "krypt_tensor_batch({}, (int64_t)({}), (int64_t)({}))",
                    ptr_expr, index, size
                )
            }
            "Tensor.slice_rows" => {
                let s = self.emit_expr(&args[0]);
                let e = self.emit_expr(&args[1]);
                format!(
                    "krypt_tensor_slice_rows({}, (int64_t)({}), (int64_t)({}))",
                    ptr_expr, s, e
                )
            }
            "Tensor.reshape" => {
                let r = self.emit_expr(&args[0]);
                let c = self.emit_expr(&args[1]);
                format!(
                    "krypt_tensor_reshape({}, (int64_t)({}), (int64_t)({}))",
                    ptr_expr, r, c
                )
            }
            "Tensor.add" => {
                let b = self.emit_tensor_ptr_arg(&args[0]);
                format!("krypt_tensor_add({}, {})", ptr_expr, b)
            }
            "Tensor.sub" => {
                let b = self.emit_tensor_ptr_arg(&args[0]);
                format!("krypt_tensor_sub({}, {})", ptr_expr, b)
            }
            "Tensor.mul" => {
                let b = self.emit_tensor_ptr_arg(&args[0]);
                format!("krypt_tensor_mul({}, {})", ptr_expr, b)
            }
            "Tensor.div" => {
                let b = self.emit_tensor_ptr_arg(&args[0]);
                format!("krypt_tensor_div({}, {})", ptr_expr, b)
            }
            "Tensor.scale" => {
                let s = self.emit_expr(&args[0]);
                format!("krypt_tensor_scale({}, (double)({}))", ptr_expr, s)
            }
            "Tensor.add_bias" => {
                let b = self.emit_tensor_ptr_arg(&args[0]);
                format!("krypt_tensor_add_bias({}, {})", ptr_expr, b)
            }
            "Tensor.matmul" => {
                let b = self.emit_tensor_ptr_arg(&args[0]);
                format!("krypt_tensor_matmul({}, {})", ptr_expr, b)
            }
            "Tensor.sum" => format!("krypt_tensor_sum({})", ptr_expr),
            "Tensor.mean" => format!("krypt_tensor_mean({})", ptr_expr),
            "Tensor.min" => format!("krypt_tensor_min({})", ptr_expr),
            "Tensor.max" => format!("krypt_tensor_max({})", ptr_expr),
            "Tensor.argmax_rows" => format!("krypt_tensor_argmax_rows({})", ptr_expr),
            "Tensor.relu" => format!("krypt_tensor_relu({})", ptr_expr),
            "Tensor.sigmoid" => format!("krypt_tensor_sigmoid({})", ptr_expr),
            "Tensor.tanh" => format!("krypt_tensor_tanh({})", ptr_expr),
            "Tensor.softmax" => format!("krypt_tensor_softmax({})", ptr_expr),
            "Tensor.sub_scaled_mut" => {
                let g = self.emit_tensor_ptr_arg(&args[0]);
                let lr = self.emit_expr(&args[1]);
                format!(
                    "krypt_tensor_sub_scaled_mut({}, {}, (double)({}))",
                    ptr_expr, g, lr
                )
            }
            "Tensor.save" => {
                let p = self.emit_str_like_arg(&args[0]);
                format!("krypt_tensor_save({}, {})", ptr_expr, p)
            }
            "DenseModel.add" => {
                let weights = self.emit_tensor_ptr_arg(&args[0]);
                let bias = self.emit_tensor_ptr_arg(&args[1]);
                let activation = self.emit_str_like_arg(&args[2]);
                format!("krypt_model_add({ptr_expr}, {weights}, {bias}, {activation})")
            }
            "DenseModel.predict" => {
                let input = self.emit_tensor_ptr_arg(&args[0]);
                format!("krypt_model_predict({ptr_expr}, {input})")
            }
            "DenseModel.save" => {
                let path = self.emit_str_like_arg(&args[0]);
                format!("krypt_model_save({ptr_expr}, {path})")
            }
            "Tape.param" => {
                let t = self.emit_tensor_ptr_arg(&args[0]);
                format!("krypt_tape_leaf({}, {}, true)", ptr_expr, t)
            }
            "Tape.input" => {
                let t = self.emit_tensor_ptr_arg(&args[0]);
                format!("krypt_tape_leaf({}, {}, false)", ptr_expr, t)
            }
            "Tape.add" => {
                let a = self.emit_expr(&args[0]);
                let b = self.emit_expr(&args[1]);
                format!("krypt_tape_binary({}, 1, {}, {})", ptr_expr, a, b)
            }
            "Tape.sub" => {
                let a = self.emit_expr(&args[0]);
                let b = self.emit_expr(&args[1]);
                format!("krypt_tape_binary({}, 2, {}, {})", ptr_expr, a, b)
            }
            "Tape.mul" => {
                let a = self.emit_expr(&args[0]);
                let b = self.emit_expr(&args[1]);
                format!("krypt_tape_binary({}, 3, {}, {})", ptr_expr, a, b)
            }
            "Tape.matmul" => {
                let a = self.emit_expr(&args[0]);
                let b = self.emit_expr(&args[1]);
                format!("krypt_tape_matmul({}, {}, {})", ptr_expr, a, b)
            }
            "Tape.add_bias" => {
                let a = self.emit_expr(&args[0]);
                let b = self.emit_expr(&args[1]);
                format!("krypt_tape_add_bias({}, {}, {})", ptr_expr, a, b)
            }
            "Tape.relu" => {
                let x = self.emit_expr(&args[0]);
                format!("krypt_tape_unary({}, 6, {})", ptr_expr, x)
            }
            "Tape.sigmoid" => {
                let x = self.emit_expr(&args[0]);
                format!("krypt_tape_unary({}, 7, {})", ptr_expr, x)
            }
            "Tape.tanh" => {
                let x = self.emit_expr(&args[0]);
                format!("krypt_tape_unary({}, 8, {})", ptr_expr, x)
            }
            "Tape.mse_loss" => {
                let a = self.emit_expr(&args[0]);
                let b = self.emit_expr(&args[1]);
                format!("krypt_tape_mse_loss({}, {}, {})", ptr_expr, a, b)
            }
            "Tape.cross_entropy_loss" => {
                let a = self.emit_expr(&args[0]);
                let b = self.emit_expr(&args[1]);
                format!("krypt_tape_ce_loss({}, {}, {})", ptr_expr, a, b)
            }
            "Tape.backward" => {
                let l = self.emit_expr(&args[0]);
                format!("krypt_tape_backward({}, {})", ptr_expr, l)
            }
            "Tape.zero_grad" => format!("krypt_tape_zero_grad({})", ptr_expr),
            "Tape.sgd_step" => {
                let param = self.emit_expr(&args[0]);
                let v = self.emit_expr(&args[1]);
                let lr = self.emit_expr(&args[2]);
                format!(
                    "krypt_tape_sgd_step({}, {}, {}, (double)({}))",
                    ptr_expr, param, v, lr
                )
            }
            "Tape.value" => {
                let v = self.emit_expr(&args[0]);
                format!("krypt_tape_value({}, {})", ptr_expr, v)
            }
            "Tape.grad" => {
                let v = self.emit_expr(&args[0]);
                format!("krypt_tape_grad({}, {})", ptr_expr, v)
            }
            _ => "((void)0)".to_string(),
        }
    }

    pub(super) fn emit_ml_stdlib_helpers(&mut self) {
        if self.checked.vec_types.contains(&Type::I64) {
            let vname = Type::Vec(Box::new(Type::I64)).mangle_c_ident();
            self.line(&format!(
                "static {} krypt_tensor_argmax_rows(const KryptTensor* t) {{",
                vname
            ));
            self.line(&format!("    {} out = krypt_new_{}();", vname, vname));
            self.line("    for (int64_t r = 0; r < t->rows; r++) {");
            self.line("        int64_t best = 0;");
            self.line("        if (t->cols > 0) {");
            self.line("            double mv = krypt_get(t, r * t->cols);");
            self.line("            for (int64_t c = 1; c < t->cols; c++) {");
            self.line("                double v = krypt_get(t, r * t->cols + c);");
            self.line("                if (v > mv) { mv = v; best = c; }");
            self.line("            }");
            self.line("        }");
            self.line(&format!("        krypt_push_{}(&out, best);", vname));
            self.line("    }");
            self.line("    return out;");
            self.line("}");
            self.line("");
        }

        let has_res_tensor = self
            .checked
            .result_types
            .contains(&(Type::Tensor, Type::Str));

        for (elem, suffix) in [(Type::F64, ""), (Type::F32, "_f32")] {
            if !has_res_tensor || !self.checked.vec_types.contains(&elem) {
                continue;
            }
            let is_f32 = elem == Type::F32;
            let rname = Type::Result(Box::new(Type::Tensor), Box::new(Type::Str)).mangle_c_ident();
            let vec_name = Type::Vec(Box::new(elem)).mangle_c_ident();
            self.line(&format!(
                "static {} krypt_tensor_from_vec{suffix}(int64_t rows, int64_t cols, const {}* data) {{",
                rname, vec_name
            ));
            self.line(&format!("    {} out;", rname));
            self.line(&format!(
                "    if (!krypt_tensor_valid_shape(rows, cols, {is_f32}) || rows * cols != data->len) {{",
            ));
            self.line(&format!("        out.is_ok = false; out.data.err = \"Tensor.from_vec{suffix}: shape does not match data length\"; return out;"));
            self.line("    }");
            self.line(&format!(
                "    KryptTensor t = krypt_tensor_alloc(rows, cols, {is_f32});"
            ));
            self.line(
                "    if (t.len > 0) memcpy(t.data, data->data, (size_t)t.len * sizeof(*data->data));",
            );
            self.line("    out.is_ok = true; out.data.ok = t; return out;");
            self.line("}");
            self.line("");
        }

        if self
            .checked
            .result_types
            .contains(&(Type::DenseModel, Type::Str))
        {
            let rname =
                Type::Result(Box::new(Type::DenseModel), Box::new(Type::Str)).mangle_c_ident();
            self.emit_result_adapter(
                &rname,
                "krypt_model_load(const char* path)",
                "krypt_read_model(path, &out.data.ok)",
            );
        }

        if has_res_tensor {
            let rname = Type::Result(Box::new(Type::Tensor), Box::new(Type::Str)).mangle_c_ident();
            self.line(&format!(
                "static {} krypt_tensor_reshape(const KryptTensor* t, int64_t rows, int64_t cols) {{",
                rname
            ));
            self.line(&format!("    {} out;", rname));
            self.line("    if (!krypt_tensor_valid_shape(rows, cols, t->is_f32) || rows * cols != t->len) {");
            self.line("        out.is_ok = false; out.data.err = \"Tensor.reshape: total element count mismatch\"; return out;");
            self.line("    }");
            self.line("    KryptTensor nt = krypt_tensor_clone(t);");
            self.line("    nt.rows = rows; nt.cols = cols;");
            self.line("    out.is_ok = true; out.data.ok = nt; return out;");
            self.line("}");
            self.line("");

            for (signature, call) in [
                (
                    "krypt_model_predict(const KryptDenseModel* model, const KryptTensor* input)",
                    "krypt_dense_predict(model, input, &out.data.ok)",
                ),
                (
                    "krypt_tensor_load(const char* path)",
                    "krypt_read_tensor(path, &out.data.ok)",
                ),
                (
                    "krypt_ml_load_csv(const char* path, bool has_header)",
                    "krypt_read_csv(path, has_header, &out.data.ok)",
                ),
            ] {
                self.emit_result_adapter(&rname, signature, call);
            }
        }

        if self.checked.result_types.contains(&(Type::Unit, Type::Str)) {
            let rname = Type::Result(Box::new(Type::Unit), Box::new(Type::Str)).mangle_c_ident();
            self.emit_result_adapter(
                &rname,
                "krypt_model_add(KryptDenseModel* model, const KryptTensor* weights, const KryptTensor* bias, const char* activation)",
                "krypt_dense_add(model, weights, bias, activation)",
            );
            self.emit_result_adapter(
                &rname,
                "krypt_model_save(const KryptDenseModel* model, const char* path)",
                "krypt_write_model(model, path)",
            );
            self.emit_result_adapter(
                &rname,
                "krypt_tensor_save(const KryptTensor* t, const char* path)",
                "krypt_write_tensor(t, path)",
            );
        }
    }
}
