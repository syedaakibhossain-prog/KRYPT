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
            "zeros" | "ones" => {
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
            "eye" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error("Tensor.eye(n) expects 1 argument", span));
                }
                self.check_i64_arg(&args[0])?;
                Type::Tensor
            }
            "from_vec" => {
                if args.len() != 3 {
                    return Err(Diagnostic::error(
                        "Tensor.from_vec(rows, cols, data) expects 3 arguments",
                        span,
                    ));
                }
                self.check_i64_arg(&args[0])?;
                self.check_i64_arg(&args[1])?;
                let vec_f64 = Type::Vec(Box::new(Type::F64));
                let data_ty = if matches!(args[2].kind, ExprKind::VecLit(_)) {
                    self.check_expr(&args[2], Some(&vec_f64))?
                } else {
                    self.check_expr_borrow_read(&args[2])?
                };
                if peel_ref(&data_ty) != &vec_f64 {
                    return Err(Diagnostic::error(
                        format!("expected 'Vec[f64]' or '&Vec[f64]', found '{}'", data_ty),
                        args[2].span,
                    ));
                }
                Type::Result(Box::new(Type::Tensor), Box::new(Type::Str))
            }
            "uniform" => {
                if args.len() != 5 {
                    return Err(Diagnostic::error(
                        "Tensor.uniform(rows, cols, lo, hi, seed) expects 5 arguments",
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
            "randn" => {
                if args.len() != 3 {
                    return Err(Diagnostic::error(
                        "Tensor.randn(rows, cols, seed) expects 3 arguments",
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
        self.call_targets.insert(
            (span.start, span.end),
            CallTarget::Builtin(format!("Tensor.{}", method)),
        );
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
            "clone" | "transpose" | "relu" | "sigmoid" | "tanh" | "softmax" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        format!(".{}() takes 0 arguments", method),
                        span,
                    ));
                }
                Type::Tensor
            }
            "slice_rows" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        ".slice_rows(start, end) takes 2 arguments",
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
        self.call_targets.insert(
            (span.start, span.end),
            CallTarget::Builtin(format!("Tensor.{}", method)),
        );
        Ok(Some(ret))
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
        self.call_targets.insert(
            (span.start, span.end),
            CallTarget::Builtin(format!("Tape.{}", method)),
        );
        Ok(Some(ret))
    }

    pub(super) fn check_std_ml_call(
        &mut self,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        self.needs_math = true;
        self.uses_ml = true;
        let ret = match method {
            "load_csv" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        "std.ml.load_csv(path, has_header) expects 2 arguments",
                        span,
                    ));
                }
                self.check_str_like_arg(&args[0])?;
                let hb = self.check_expr(&args[1], Some(&Type::Bool))?;
                self.expect_type(&Type::Bool, &hb, args[1].span)?;
                Type::Result(Box::new(Type::Tensor), Box::new(Type::Str))
            }
            "slice_train" | "slice_test" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        format!("std.ml.{}(data, ratio) expects 2 arguments", method),
                        span,
                    ));
                }
                self.check_tensor_ref_arg(&args[0])?;
                self.check_f64_arg(&args[1])?;
                Type::Tensor
            }
            "standardize" | "minmax_scale" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        format!("std.ml.{}(&mut data) expects 1 argument", method),
                        span,
                    ));
                }
                self.check_tensor_mut_arg(&args[0])?;
                Type::Unit
            }
            "mse" | "accuracy" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        format!("std.ml.{}(pred, target) expects 2 arguments", method),
                        span,
                    ));
                }
                self.check_tensor_ref_arg(&args[0])?;
                self.check_tensor_ref_arg(&args[1])?;
                Type::F64
            }
            "adam_step" => {
                if args.len() != 6 {
                    return Err(Diagnostic::error(
                        "std.ml.adam_step(&mut param, grad, &mut m, &mut v, lr, step) expects 6 arguments",
                        span,
                    ));
                }
                self.check_tensor_mut_arg(&args[0])?;
                self.check_tensor_ref_arg(&args[1])?;
                self.check_tensor_mut_arg(&args[2])?;
                self.check_tensor_mut_arg(&args[3])?;
                self.check_f64_arg(&args[4])?;
                self.check_i64_arg(&args[5])?;
                Type::Unit
            }
            _ => {
                return Err(Diagnostic::error(
                    format!("standard module 'std.ml' has no function '{}'", method),
                    span,
                ));
            }
        };
        self.register_generic_type(&ret);
        self.call_targets.insert(
            (span.start, span.end),
            CallTarget::Builtin(format!("std.ml.{}", method)),
        );
        Ok(ret)
    }
}
