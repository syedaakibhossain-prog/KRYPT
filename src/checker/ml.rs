use crate::span::{Diagnostic, Span};
use crate::types::Type;

use super::*;

impl Checker {
    pub(super) fn check_i64_arg(&mut self, arg: &Expr) -> Result<(), Diagnostic> {
        let ty = self.check_expr(arg, Some(&Type::I64))?;
        self.expect_type(&Type::I64, &ty, arg.span)
    }

    pub(super) fn check_f64_arg(&mut self, arg: &Expr) -> Result<(), Diagnostic> {
        let ty = self.check_expr(arg, Some(&Type::F64))?;
        self.expect_type(&Type::F64, &ty, arg.span)
    }

    pub(super) fn check_var_arg(&mut self, arg: &Expr) -> Result<(), Diagnostic> {
        let ty = self.check_expr(arg, Some(&Type::Var))?;
        self.expect_type(&Type::Var, &ty, arg.span)
    }

    pub(super) fn check_tensor_ref_arg(&mut self, arg: &Expr) -> Result<(), Diagnostic> {
        let ty = self.check_expr_borrow_read(arg)?;
        if peel_ref(&ty) == &Type::Tensor {
            Ok(())
        } else {
            Err(Diagnostic::error(
                format!("expected '&Tensor' or 'Tensor', found '{}'", ty),
                arg.span,
            ))
        }
    }

    pub(super) fn check_tensor_mut_arg(&mut self, arg: &Expr) -> Result<(), Diagnostic> {
        let expected_mut = Type::Ref {
            is_mut: true,
            inner: Box::new(Type::Tensor),
        };
        let ty = self.check_expr(arg, Some(&expected_mut))?;
        self.expect_type(&expected_mut, &ty, arg.span)
    }

    pub(super) fn check_tensor_static_call(
        &mut self,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        self.needs_math = true;
        self.uses_ml = true;
        let ret = match method {
            "zeros" | "ones" | "zeros_f32" | "ones_f32" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        format!("Tensor.{}(rows, cols) expects 2 arguments", method),
                        span,
                    ));
                }
                self.check_i64_arg(&args[0])?;
                self.check_i64_arg(&args[1])?;
                Type::Tensor
            }
            "eye" | "eye_f32" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        format!("Tensor.{method}(n) expects 1 argument"),
                        span,
                    ));
                }
                self.check_i64_arg(&args[0])?;
                Type::Tensor
            }
            "from_vec" | "from_vec_f32" => {
                if args.len() != 3 {
                    return Err(Diagnostic::error(
                        format!("Tensor.{method}(rows, cols, data) expects 3 arguments"),
                        span,
                    ));
                }
                self.check_i64_arg(&args[0])?;
                self.check_i64_arg(&args[1])?;
                let elem = if method == "from_vec_f32" {
                    Type::F32
                } else {
                    Type::F64
                };
                let vector = Type::Vec(Box::new(elem));
                let data_ty = if matches!(args[2].kind, ExprKind::VecLit(_)) {
                    self.check_expr(&args[2], Some(&vector))?
                } else {
                    self.check_expr_borrow_read(&args[2])?
                };
                if peel_ref(&data_ty) != &vector {
                    return Err(Diagnostic::error(
                        format!("expected '{vector}' or '&{vector}', found '{}'", data_ty),
                        args[2].span,
                    ));
                }
                Type::Result(Box::new(Type::Tensor), Box::new(Type::Str))
            }
            "uniform" | "uniform_f32" => {
                if args.len() != 5 {
                    return Err(Diagnostic::error(
                        format!("Tensor.{method}(rows, cols, lo, hi, seed) expects 5 arguments"),
                        span,
                    ));
                }
                self.check_i64_arg(&args[0])?;
                self.check_i64_arg(&args[1])?;
                self.check_f64_arg(&args[2])?;
                self.check_f64_arg(&args[3])?;
                self.check_i64_arg(&args[4])?;
                Type::Tensor
            }
            "randn" | "randn_f32" => {
                if args.len() != 3 {
                    return Err(Diagnostic::error(
                        format!("Tensor.{method}(rows, cols, seed) expects 3 arguments"),
                        span,
                    ));
                }
                self.check_i64_arg(&args[0])?;
                self.check_i64_arg(&args[1])?;
                self.check_i64_arg(&args[2])?;
                Type::Tensor
            }
            "load" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "Tensor.load(path) expects 1 argument",
                        span,
                    ));
                }
                self.check_str_like_arg(&args[0])?;
                Type::Result(Box::new(Type::Tensor), Box::new(Type::Str))
            }
            _ => {
                return Err(Diagnostic::error(
                    format!("Tensor has no associated function '{}'", method),
                    span,
                ));
            }
        };
        self.register_generic_type(&ret);
        self.info
            .call_targets
            .insert(span.id, CallTarget::Builtin(format!("Tensor.{}", method)));
        Ok(ret)
    }

    pub(super) fn check_tensor_method_call(
        &mut self,
        receiver: &Expr,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Option<Type>, Diagnostic> {
        self.needs_math = true;
        self.uses_ml = true;
        let ret = match method {
            "rows" | "cols" | "len" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        format!(".{}() takes 0 arguments", method),
                        span,
                    ));
                }
                Type::I64
            }
            "at" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(".at(r, c) takes 2 arguments", span));
                }
                self.check_i64_arg(&args[0])?;
                self.check_i64_arg(&args[1])?;
                Type::F64
            }
            "set" => {
                if args.len() != 3 {
                    return Err(Diagnostic::error(".set(r, c, val) takes 3 arguments", span));
                }
                self.ensure_mut_receiver(receiver, "Tensor", span)?;
                self.check_i64_arg(&args[0])?;
                self.check_i64_arg(&args[1])?;
                self.check_f64_arg(&args[2])?;
                Type::Unit
            }
            "is_f32" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".is_f32() takes 0 arguments", span));
                }
                Type::Bool
            }
            "clone" | "to_f32" | "to_f64" | "transpose" | "relu" | "sigmoid" | "tanh"
            | "softmax" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        format!(".{}() takes 0 arguments", method),
                        span,
                    ));
                }
                Type::Tensor
            }
            "batch_count" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        ".batch_count(size) takes 1 argument",
                        span,
                    ));
                }
                self.check_i64_arg(&args[0])?;
                Type::I64
            }
            "slice_rows" | "batch" => {
                if args.len() != 2 {
                    let signature = if method == "batch" {
                        ".batch(index, size)"
                    } else {
                        ".slice_rows(start, end)"
                    };
                    return Err(Diagnostic::error(
                        format!("{signature} takes 2 arguments"),
                        span,
                    ));
                }
                self.check_i64_arg(&args[0])?;
                self.check_i64_arg(&args[1])?;
                Type::Tensor
            }
            "reshape" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        ".reshape(rows, cols) takes 2 arguments",
                        span,
                    ));
                }
                self.check_i64_arg(&args[0])?;
                self.check_i64_arg(&args[1])?;
                Type::Result(Box::new(Type::Tensor), Box::new(Type::Str))
            }
            "add" | "sub" | "mul" | "div" | "add_bias" | "matmul" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        format!(".{}(other) takes 1 argument", method),
                        span,
                    ));
                }
                self.check_tensor_ref_arg(&args[0])?;
                Type::Tensor
            }
            "scale" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".scale(s) takes 1 argument", span));
                }
                self.check_f64_arg(&args[0])?;
                Type::Tensor
            }
            "sum" | "mean" | "min" | "max" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        format!(".{}() takes 0 arguments", method),
                        span,
                    ));
                }
                Type::F64
            }
            "argmax_rows" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".argmax_rows() takes 0 arguments", span));
                }
                Type::Vec(Box::new(Type::I64))
            }
            "sub_scaled_mut" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        ".sub_scaled_mut(grad, lr) takes 2 arguments",
                        span,
                    ));
                }
                self.ensure_mut_receiver(receiver, "Tensor", span)?;
                self.check_tensor_ref_arg(&args[0])?;
                self.check_f64_arg(&args[1])?;
                Type::Unit
            }
            "save" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".save(path) takes 1 argument", span));
                }
                self.check_str_like_arg(&args[0])?;
                Type::Result(Box::new(Type::Unit), Box::new(Type::Str))
            }
            _ => return Ok(None),
        };
        self.register_generic_type(&ret);
        self.info
            .call_targets
            .insert(span.id, CallTarget::Builtin(format!("Tensor.{}", method)));
        Ok(Some(ret))
    }

    pub(super) fn check_dense_model_call(
        &mut self,
        receiver: Option<&Expr>,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        self.needs_math = true;
        self.uses_ml = true;
        let fallible = |ty| Type::Result(Box::new(ty), Box::new(Type::Str));
        let ret = match (receiver, method, args) {
            (None, "new", []) => Type::DenseModel,
            (None, "load", [path]) => {
                self.check_str_like_arg(path)?;
                fallible(Type::DenseModel)
            }
            (Some(model), "add", [weights, bias, activation]) => {
                self.ensure_mut_receiver(model, "DenseModel", span)?;
                self.check_tensor_ref_arg(weights)?;
                self.check_tensor_ref_arg(bias)?;
                self.check_str_like_arg(activation)?;
                fallible(Type::Unit)
            }
            (Some(_), "save", [path]) => {
                self.check_str_like_arg(path)?;
                fallible(Type::Unit)
            }
            (Some(_), "predict", [input]) => {
                self.check_tensor_ref_arg(input)?;
                fallible(Type::Tensor)
            }
            _ => return Err(Diagnostic::error(
                format!("invalid DenseModel.{method} call. Use DenseModel.new(), DenseModel.load(path), model.add(&weights, &bias, activation), model.save(path) or model.predict(&input)"),
                span,
            )),
        };
        self.register_generic_type(&ret);
        self.info
            .call_targets
            .insert(span.id, CallTarget::Builtin(format!("DenseModel.{method}")));
        Ok(ret)
    }

    pub(super) fn check_tape_method_call(
        &mut self,
        receiver: &Expr,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Option<Type>, Diagnostic> {
        self.needs_math = true;
        self.uses_ml = true;
        let ret = match method {
            "param" | "input" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        format!(".{}(tensor) takes 1 argument", method),
                        span,
                    ));
                }
                self.ensure_mut_receiver(receiver, "Tape", span)?;
                self.check_tensor_ref_arg(&args[0])?;
                Type::Var
            }
            "add" | "sub" | "mul" | "matmul" | "add_bias" | "mse_loss" | "cross_entropy_loss" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        format!(".{}(a, b) takes 2 arguments", method),
                        span,
                    ));
                }
                self.ensure_mut_receiver(receiver, "Tape", span)?;
                self.check_var_arg(&args[0])?;
                self.check_var_arg(&args[1])?;
                Type::Var
            }
            "relu" | "sigmoid" | "tanh" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        format!(".{}(x) takes 1 argument", method),
                        span,
                    ));
                }
                self.ensure_mut_receiver(receiver, "Tape", span)?;
                self.check_var_arg(&args[0])?;
                Type::Var
            }
            "backward" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".backward(loss) takes 1 argument", span));
                }
                self.ensure_mut_receiver(receiver, "Tape", span)?;
                self.check_var_arg(&args[0])?;
                Type::Unit
            }
            "zero_grad" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".zero_grad() takes 0 arguments", span));
                }
                self.ensure_mut_receiver(receiver, "Tape", span)?;
                Type::Unit
            }
            "sgd_step" => {
                if args.len() != 3 {
                    return Err(Diagnostic::error(
                        ".sgd_step(&mut param, var, lr) takes 3 arguments",
                        span,
                    ));
                }
                self.check_tensor_mut_arg(&args[0])?;
                self.check_var_arg(&args[1])?;
                self.check_f64_arg(&args[2])?;
                Type::Unit
            }
            "value" | "grad" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        format!(".{}(v) takes 1 argument", method),
                        span,
                    ));
                }
                self.check_var_arg(&args[0])?;
                Type::Tensor
            }
            _ => return Ok(None),
        };
        self.register_generic_type(&ret);
        self.info
            .call_targets
            .insert(span.id, CallTarget::Builtin(format!("Tape.{}", method)));
        Ok(Some(ret))
    }
}
