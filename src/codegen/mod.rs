use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

use crate::ast::*;
use crate::checker::{CheckedModule, FnTypeInfo, MonoFn};
use crate::drops::Cleanup;
use crate::types::{sanitize_c_ident, Type};

mod expr;
mod fns;
mod ml;
mod runtime;
mod stmt;
mod types;

pub fn emit_c(_module: &Module, checked: &CheckedModule) -> String {
    let mut cg = Codegen::new(checked);
    cg.emit_body_sections();
    cg.emit_c_main();
    cg.out
}

pub fn emit_c_tests(_module: &Module, checked: &CheckedModule) -> String {
    let mut cg = Codegen::new(checked);
    cg.emit_body_sections();
    cg.emit_c_test_runner();
    cg.out
}

#[derive(Debug, Clone)]
struct OwnedLocal {
    c_name: String,
    flag_name: String,
    ty: Type,
}

struct Codegen<'a> {
    checked: &'a CheckedModule,
    out: String,
    indent: usize,
    tmp_counter: usize,
    owned_scopes: Vec<Vec<OwnedLocal>>,
    var_scopes: Vec<HashMap<String, String>>,
    variant_to_enum: HashMap<String, String>,
    cur_info: Option<&'a FnTypeInfo>,
    current_return: Type,
}

impl<'a> Codegen<'a> {
    fn new(checked: &'a CheckedModule) -> Self {
        let mut cg = Self {
            checked,
            out: String::new(),
            indent: 0,
            tmp_counter: 0,
            owned_scopes: Vec::new(),
            var_scopes: Vec::new(),
            variant_to_enum: HashMap::new(),
            cur_info: None,
            current_return: Type::Unit,
        };
        for (ename, einfo) in &checked.enums {
            for v in &einfo.variants {
                cg.variant_to_enum.insert(v.name.clone(), ename.clone());
            }
        }
        cg
    }

    fn emit_body_sections(&mut self) {
        self.emit_header();
        self.emit_types();
        self.emit_extern_decls();
        self.emit_fn_forward_decls();
        self.emit_fns();
    }

    fn line(&mut self, s: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn fresh_tmp(&mut self, prefix: &str) -> String {
        self.tmp_counter += 1;
        format!("_kr_{}_{}", prefix, self.tmp_counter)
    }

    fn alloc_local_c_name(&mut self, name: &str) -> String {
        let already_bound = self.var_scopes.iter().any(|s| s.contains_key(name));
        let c_name = if !already_bound {
            c_ident(name)
        } else {
            self.tmp_counter += 1;
            format!("_kr_v_{}_{}", sanitize_c_ident(name), self.tmp_counter)
        };
        if let Some(scope) = self.var_scopes.last_mut() {
            scope.insert(name.to_string(), c_name.clone());
        }
        c_name
    }

    fn lookup_local_c_name(&self, name: &str) -> String {
        for scope in self.var_scopes.iter().rev() {
            if let Some(cn) = scope.get(name) {
                return cn.clone();
            }
        }
        c_ident(name)
    }

    fn register_temp_owned(&mut self, c_name: String, ty: Type) {
        if ty.needs_drop(&self.checked.structs, &self.checked.enums)
            && !self.owned_scopes.is_empty()
        {
            let flag = self.fresh_tmp("owntmp");
            self.line(&format!("bool {} = true;", flag));
            self.owned_scopes.last_mut().unwrap().push(OwnedLocal {
                c_name,
                flag_name: flag,
                ty,
            });
        }
    }

    fn info(&self) -> &'a FnTypeInfo {
        self.cur_info
            .expect("expression emission needs a checked body")
    }

    fn expr_type(&self, expr: &Expr) -> Type {
        self.info()
            .expr_types
            .get(&expr.span.id)
            .map(|n| n.ty.clone())
            .unwrap_or(Type::Unit)
    }
}

fn c_fn_name(name: &str) -> String {
    if name.starts_with("std.") {
        format!("krypt_{}", name.replace('.', "_"))
    } else if name == "main" {
        "krypt_main".to_string()
    } else {
        c_ident(name)
    }
}

fn c_ident(name: &str) -> String {
    match name {
        "auto" | "break" | "case" | "char" | "const" | "continue" | "default" | "do" | "double"
        | "else" | "enum" | "extern" | "float" | "for" | "goto" | "if" | "inline" | "int"
        | "long" | "register" | "restrict" | "return" | "short" | "signed" | "sizeof"
        | "static" | "struct" | "switch" | "typedef" | "union" | "unsigned" | "void"
        | "volatile" | "while" | "_Bool" | "_Complex" | "_Imaginary" | "bool" | "true"
        | "false" | "NULL" | "stdin" | "stdout" | "stderr" | "FILE" | "size_t" | "ptrdiff_t"
        | "int8_t" | "int16_t" | "int32_t" | "int64_t" | "uint8_t" | "uint16_t" | "uint32_t"
        | "uint64_t" | "intptr_t" | "uintptr_t" => {
            format!("kr_kw_{}", name)
        }
        _ => name.to_string(),
    }
}

fn mono_fn_signature_c(mf: &MonoFn) -> String {
    let cname = c_fn_name(&mf.c_name);
    let mut parts = Vec::new();
    if let (Some(recv), Some(st)) = (mf.receiver, &mf.self_ty) {
        let self_c = match recv {
            ReceiverKind::Value { .. } => c_type(st),
            ReceiverKind::Ref { is_mut: true } => format!("{}*", c_type(st)),
            ReceiverKind::Ref { is_mut: false } => format!("const {}*", c_type(st)),
        };
        parts.push(format!("{} self", self_c));
    }
    for (pname, pty) in &mf.sig.params {
        parts.push(format!("{} {}", c_type(pty), c_ident(pname)));
    }
    let params_str = if parts.is_empty() {
        "void".to_string()
    } else {
        parts.join(", ")
    };
    format!(
        "static {} {}({})",
        c_type(&mf.sig.return_type),
        cname,
        params_str
    )
}

fn c_type(ty: &Type) -> String {
    match ty {
        Type::Unit | Type::Never => "void".to_string(),
        Type::Bool => "bool".to_string(),
        Type::I8 => "int8_t".to_string(),
        Type::I16 => "int16_t".to_string(),
        Type::I32 => "int32_t".to_string(),
        Type::I64 => "int64_t".to_string(),
        Type::Isize => "ptrdiff_t".to_string(),
        Type::U8 => "uint8_t".to_string(),
        Type::U16 => "uint16_t".to_string(),
        Type::U32 => "uint32_t".to_string(),
        Type::U64 => "uint64_t".to_string(),
        Type::Usize => "size_t".to_string(),
        Type::F32 => "float".to_string(),
        Type::F64 => "double".to_string(),
        Type::Str => "const char*".to_string(),
        Type::OwnedString => "KryptString".to_string(),
        Type::Tensor => "KryptTensor".to_string(),
        Type::DenseModel => "KryptDenseModel".to_string(),
        Type::Tape => "KryptTape".to_string(),
        Type::Var => "KryptVar".to_string(),
        Type::Ref { is_mut, inner } => {
            if let Type::DynTrait(t) = inner.as_ref() {
                format!("kr_Dyn_{}", sanitize_c_ident(t))
            } else if *is_mut {
                format!("{}*", c_type(inner))
            } else {
                format!("const {}*", c_type(inner))
            }
        }
        Type::RawPtr { is_mut, inner } => {
            if *is_mut {
                format!("{}*", c_type(inner))
            } else {
                format!("const {}*", c_type(inner))
            }
        }
        Type::DynTrait(t) => format!("kr_Dyn_{}", sanitize_c_ident(t)),
        Type::Struct(name) | Type::Enum(name) => c_ident(name),
        Type::Slice(_)
        | Type::Vec(_)
        | Type::Box(_)
        | Type::HashMap(_, _)
        | Type::JoinHandle(_)
        | Type::Channel(_)
        | Type::Mutex(_)
        | Type::Option(_)
        | Type::Result(_, _)
        | Type::Fn { .. } => ty.mangle_c_ident(),
        Type::TypeParam(_) => "void*".to_string(),
    }
}

fn peel_ref_type(ty: &Type) -> &Type {
    match ty {
        Type::Ref { inner, .. } => inner.as_ref(),
        other => other,
    }
}

fn uses_incomplete_value_type(ty: &Type) -> bool {
    match ty {
        Type::Struct(_) | Type::Enum(_) => true,
        Type::Option(inner) => uses_incomplete_value_type(inner),
        Type::Result(a, b) => uses_incomplete_value_type(a) || uses_incomplete_value_type(b),
        // Box, Slice, Vec, Ref, RawPtr are pointer-backed so they never require complete struct defs
        _ => false,
    }
}

fn type_deps_ready(
    ty: &Type,
    user_emitted: &BTreeSet<String>,
    opt_emitted: &BTreeSet<Type>,
) -> bool {
    match ty {
        Type::Struct(n) | Type::Enum(n) => user_emitted.contains(n),
        Type::Option(inner) => {
            opt_emitted.contains(ty)
                || (!uses_incomplete_value_type(inner)
                    || match inner.as_ref() {
                        Type::Struct(n) | Type::Enum(n) => user_emitted.contains(n),
                        _ => true,
                    })
        }
        Type::Result(_, _) => opt_emitted.contains(ty),
        // Pointers / Vec / Box / Slice are always ready
        _ => true,
    }
}

fn c_string_literal(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\0' => out.push_str("\\000"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn escape_printf_char(ch: char) -> String {
    match ch {
        '%' => "%%".to_string(),
        '\n' => "\\n".to_string(),
        '\r' => "\\r".to_string(),
        '\t' => "\\t".to_string(),
        '\\' => "\\\\".to_string(),
        '"' => "\\\"".to_string(),
        '\0' => "\\000".to_string(),
        c => c.to_string(),
    }
}
