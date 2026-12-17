use crate::span::{Diagnostic, Span};
use crate::types::{EnumInfo, StructInfo, Type, VariantInfo};

use super::*;

impl Checker {
    pub(super) fn resolve_type(&mut self, t: &TypeExpr) -> Result<Type, Diagnostic> {
        match &t.kind {
            TypeExprKind::Unit => Ok(Type::Unit),
            TypeExprKind::Ref { is_mut, inner } => {
                if let TypeExprKind::DynTrait(trait_name) = &inner.kind {
                    self.ensure_dyn_trait_resolved(trait_name, inner.span)?;
                    return Ok(Type::Ref {
                        is_mut: *is_mut,
                        inner: Box::new(Type::DynTrait(trait_name.clone())),
                    });
                }
                let inner_ty = self.resolve_type(inner)?;
                Ok(Type::Ref {
                    is_mut: *is_mut,
                    inner: Box::new(inner_ty),
                })
            }
            TypeExprKind::Ptr { is_mut, inner } => {
                let inner_ty = self.resolve_type(inner)?;
                Ok(Type::RawPtr {
                    is_mut: *is_mut,
                    inner: Box::new(inner_ty),
                })
            }
            TypeExprKind::Slice(inner) => {
                let inner_ty = self.resolve_type(inner)?;
                let sl = Type::Slice(Box::new(inner_ty));
                self.register_generic_type(&sl);
                Ok(sl)
            }
            TypeExprKind::Fn { params, ret } => {
                let mut p_tys = Vec::new();
                for p in params {
                    p_tys.push(self.resolve_type(p)?);
                }
                let r_ty = self.resolve_type(ret)?;
                let fty = Type::Fn {
                    params: p_tys,
                    ret: Box::new(r_ty),
                };
                self.register_generic_type(&fty);
                Ok(fty)
            }
            TypeExprKind::DynTrait(trait_name) => Err(Diagnostic::error(
                format!(
                    "trait object 'dyn {}' must be behind a reference ('&dyn {}' or '&mut dyn {}')",
                    trait_name, trait_name, trait_name
                ),
                t.span,
            )),
            TypeExprKind::Named(name, args) => self.resolve_named_type(name, args, t.span),
        }
    }

    pub(super) fn resolve_named_type(
        &mut self,
        name: &str,
        args: &[TypeExpr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        if name == "Self" {
            if !args.is_empty() {
                return Err(Diagnostic::error(
                    "'Self' cannot take generic arguments",
                    span,
                ));
            }
            return self.current_self_ty.clone().ok_or_else(|| {
                Diagnostic::error("'Self' can only be used inside 'impl' or 'trait'", span)
            });
        }

        if let Some(subst) = self.current_type_subst.get(name) {
            if !args.is_empty() {
                return Err(Diagnostic::error(
                    format!("type parameter '{}' cannot take generic arguments", name),
                    span,
                ));
            }
            return Ok(subst.clone());
        }

        match name {
            "Option" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "Option[...] expects exactly 1 type argument",
                        span,
                    ));
                }
                let inner = self.resolve_type(&args[0])?;
                let ty = Type::Option(Box::new(inner));
                self.register_generic_type(&ty);
                Ok(ty)
            }
            "Result" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        "Result[..., ...] expects exactly 2 type arguments",
                        span,
                    ));
                }
                let ok = self.resolve_type(&args[0])?;
                let err = self.resolve_type(&args[1])?;
                let ty = Type::Result(Box::new(ok), Box::new(err));
                self.register_generic_type(&ty);
                Ok(ty)
            }
            "Vec" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "Vec[...] expects exactly 1 type argument",
                        span,
                    ));
                }
                let inner = self.resolve_type(&args[0])?;
                let ty = Type::Vec(Box::new(inner));
                self.register_generic_type(&ty);
                Ok(ty)
            }
            "Box" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "Box[...] expects exactly 1 type argument",
                        span,
                    ));
                }
                let inner = self.resolve_type(&args[0])?;
                let ty = Type::Box(Box::new(inner));
                self.register_generic_type(&ty);
                Ok(ty)
            }
            "HashMap" => {
                if args.len() != 2 {
                    return Err(Diagnostic::error(
                        "HashMap[..., ...] expects exactly 2 type arguments",
                        span,
                    ));
                }
                let k = self.resolve_type(&args[0])?;
                if !is_hashable_key(&k) {
                    return Err(Diagnostic::error(
                        format!(
                            "HashMap key type '{}' must be an integer, bool, str, or String",
                            k
                        ),
                        args[0].span,
                    ));
                }
                let v = self.resolve_type(&args[1])?;
                let ty = Type::HashMap(Box::new(k), Box::new(v));
                self.register_generic_type(&ty);
                Ok(ty)
            }
            "JoinHandle" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "JoinHandle[...] expects exactly 1 type argument",
                        span,
                    ));
                }
                let inner = self.resolve_type(&args[0])?;
                let ty = Type::JoinHandle(Box::new(inner));
                self.register_generic_type(&ty);
                Ok(ty)
            }
            "Channel" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "Channel[...] expects exactly 1 type argument",
                        span,
                    ));
                }
                let inner = self.resolve_type(&args[0])?;
                if !self.is_send(&inner) || Self::contains_borrowed_refs(&inner) {
                    return Err(Diagnostic::error(
                        format!(
                            "Channel element type '{}' must be Send and contain no borrowed references",
                            inner
                        ),
                        args[0].span,
                    ));
                }
                let ty = Type::Channel(Box::new(inner));
                self.register_generic_type(&ty);
                Ok(ty)
            }
            "Mutex" => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "Mutex[...] expects exactly 1 type argument",
                        span,
                    ));
                }
                let inner = self.resolve_type(&args[0])?;
                if !self.is_send(&inner) || Self::contains_borrowed_refs(&inner) {
                    return Err(Diagnostic::error(
                        format!(
                            "Mutex inner type '{}' must be Send and contain no borrowed references",
                            inner
                        ),
                        args[0].span,
                    ));
                }
                let ty = Type::Mutex(Box::new(inner));
                self.register_generic_type(&ty);
                Ok(ty)
            }
            "Tensor" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        "Tensor does not take generic arguments",
                        span,
                    ));
                }
                self.needs_math = true;
                self.uses_ml = true;
                Ok(Type::Tensor)
            }
            "DenseModel" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        "DenseModel does not take generic arguments",
                        span,
                    ));
                }
                self.needs_math = true;
                self.uses_ml = true;
                Ok(Type::DenseModel)
            }
            "Tape" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        "Tape does not take generic arguments",
                        span,
                    ));
                }
                self.needs_math = true;
                self.uses_ml = true;
                Ok(Type::Tape)
            }
            "Var" => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        "Var does not take generic arguments",
                        span,
                    ));
                }
                self.needs_math = true;
                self.uses_ml = true;
                Ok(Type::Var)
            }
            _ if self.generic_structs.contains_key(name) => {
                let def = self.generic_structs.get(name).unwrap().clone();
                if args.len() != def.generics.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "struct '{}' expects {} generic argument(s), got {}",
                            name,
                            def.generics.len(),
                            args.len()
                        ),
                        span,
                    ));
                }
                let mut concrete_args = Vec::new();
                for a in args {
                    concrete_args.push(self.resolve_type(a)?);
                }
                self.instantiate_generic_struct(&def, &concrete_args, span)
            }
            _ if self.generic_enums.contains_key(name) => {
                let def = self.generic_enums.get(name).unwrap().clone();
                if args.len() != def.generics.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "enum '{}' expects {} generic argument(s), got {}",
                            name,
                            def.generics.len(),
                            args.len()
                        ),
                        span,
                    ));
                }
                let mut concrete_args = Vec::new();
                for a in args {
                    concrete_args.push(self.resolve_type(a)?);
                }
                self.instantiate_generic_enum(&def, &concrete_args, span)
            }
            _ => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(
                        format!("type '{}' does not take generic arguments", name),
                        span,
                    ));
                }
                match name {
                    "bool" => Ok(Type::Bool),
                    "i8" => Ok(Type::I8),
                    "i16" => Ok(Type::I16),
                    "i32" => Ok(Type::I32),
                    "i64" => Ok(Type::I64),
                    "isize" => Ok(Type::Isize),
                    "u8" => Ok(Type::U8),
                    "u16" => Ok(Type::U16),
                    "u32" => Ok(Type::U32),
                    "u64" => Ok(Type::U64),
                    "usize" => Ok(Type::Usize),
                    "f32" => Ok(Type::F32),
                    "f64" => Ok(Type::F64),
                    "str" => Ok(Type::Str),
                    "String" => Ok(Type::OwnedString),
                    _ if self.structs.contains_key(name) => Ok(Type::Struct(name.to_string())),
                    _ if self.enums.contains_key(name) => Ok(Type::Enum(name.to_string())),
                    _ => Err(Diagnostic::error(format!("unknown type '{}'", name), span)),
                }
            }
        }
    }

    pub(super) fn instantiate_generic_struct(
        &mut self,
        def: &StructDef,
        concrete_args: &[Type],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        if concrete_args
            .iter()
            .any(|t| matches!(t, Type::TypeParam(_)))
        {
            return Err(Diagnostic::error(
                "unresolved type parameter in struct instantiation",
                span,
            ));
        }
        let mangled = mangle_generic_name(&def.name, concrete_args);
        if !self.structs.contains_key(&mangled) {
            self.structs.insert(
                mangled.clone(),
                StructInfo {
                    name: mangled.clone(),
                    fields: Vec::new(),
                },
            );
            let saved_subst = self.current_type_subst.clone();
            for (gp, ct) in def.generics.iter().zip(concrete_args.iter()) {
                self.check_trait_bounds(ct, &gp.bounds, span)?;
                self.current_type_subst.insert(gp.name.clone(), ct.clone());
            }
            let mut fields = Vec::new();
            for f in &def.fields {
                let ft = self.resolve_type(&f.ty)?;
                self.register_generic_type(&ft);
                fields.push((f.name.clone(), ft));
            }
            self.current_type_subst = saved_subst;
            if let Some(info) = self.structs.get_mut(&mangled) {
                info.fields = fields;
            }
        }
        Ok(Type::Struct(mangled))
    }

    pub(super) fn instantiate_generic_enum(
        &mut self,
        def: &EnumDef,
        concrete_args: &[Type],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        let mangled = mangle_generic_name(&def.name, concrete_args);
        if !self.enums.contains_key(&mangled) {
            self.enums.insert(
                mangled.clone(),
                EnumInfo {
                    name: mangled.clone(),
                    variants: Vec::new(),
                },
            );
            let saved_subst = self.current_type_subst.clone();
            for (gp, ct) in def.generics.iter().zip(concrete_args.iter()) {
                self.check_trait_bounds(ct, &gp.bounds, span)?;
                self.current_type_subst.insert(gp.name.clone(), ct.clone());
            }
            let mut variants = Vec::new();
            for v in &def.variants {
                let mut vfields = Vec::new();
                for ft in &v.fields {
                    let ty = self.resolve_type(ft)?;
                    self.register_generic_type(&ty);
                    vfields.push(ty);
                }
                variants.push(VariantInfo {
                    name: v.name.clone(),
                    fields: vfields,
                });
            }
            self.current_type_subst = saved_subst;
            if let Some(info) = self.enums.get_mut(&mangled) {
                info.variants = variants;
            }
        }
        Ok(Type::Enum(mangled))
    }

    pub(super) fn check_trait_bounds(
        &self,
        concrete: &Type,
        bounds: &[String],
        span: Span,
    ) -> Result<(), Diagnostic> {
        let type_name = base_type_name(concrete);
        for b in bounds {
            if !self.traits.contains_key(b) {
                return Err(Diagnostic::error(format!("unknown trait '{}'", b), span));
            }
            if !self.trait_impls.contains(&(b.clone(), type_name.clone())) {
                return Err(Diagnostic::error(
                    format!("type '{}' does not implement trait '{}'", concrete, b),
                    span,
                ));
            }
        }
        Ok(())
    }

    pub(super) fn register_generic_type(&mut self, ty: &Type) {
        match ty {
            Type::Option(inner) => {
                self.register_generic_type(inner);
                self.option_types.insert((**inner).clone());
            }
            Type::Result(ok, err) => {
                self.register_generic_type(ok);
                self.register_generic_type(err);
                self.result_types.insert(((**ok).clone(), (**err).clone()));
            }
            Type::Vec(inner) => {
                self.register_generic_type(inner);
                self.vec_types.insert((**inner).clone());
            }
            Type::Slice(inner) => {
                self.register_generic_type(inner);
                self.slice_types.insert((**inner).clone());
            }
            Type::Box(inner) => {
                self.register_generic_type(inner);
                self.box_types.insert((**inner).clone());
            }
            Type::HashMap(k, v) => {
                self.register_generic_type(k);
                self.register_generic_type(v);
                self.hashmap_types.insert(((**k).clone(), (**v).clone()));
            }
            Type::JoinHandle(inner) => {
                self.needs_threads = true;
                self.register_generic_type(inner);
                self.join_handle_types.insert((**inner).clone());
            }
            Type::Channel(inner) => {
                self.needs_threads = true;
                self.register_generic_type(inner);
                self.channel_types.insert((**inner).clone());
            }
            Type::Mutex(inner) => {
                self.needs_threads = true;
                self.register_generic_type(inner);
                self.mutex_types.insert((**inner).clone());
            }
            Type::Fn { params, ret } => {
                for p in params {
                    self.register_generic_type(p);
                }
                self.register_generic_type(ret);
                self.fn_types.insert(ty.clone());
            }
            Type::Ref { inner, .. } | Type::RawPtr { inner, .. } => {
                self.register_generic_type(inner)
            }
            _ => {}
        }
    }
}
