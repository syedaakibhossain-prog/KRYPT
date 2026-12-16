use std::collections::{BTreeMap, BTreeSet};

use crate::span::Diagnostic;
use crate::types::{EnumInfo, FnSig, StructInfo, Type, VariantInfo};

use super::*;

impl Checker {
    pub(super) fn collect_definitions(&mut self, module: &Module) -> Result<(), Diagnostic> {
        // Pass 1: register non-generic and generic type names & traits
        for item in &module.items {
            match item {
                Item::Struct(s) => {
                    if self.structs.contains_key(&s.name)
                        || self.enums.contains_key(&s.name)
                        || self.generic_structs.contains_key(&s.name)
                        || self.generic_enums.contains_key(&s.name)
                    {
                        return Err(Diagnostic::error(
                            format!("duplicate type definition '{}'", s.name),
                            s.span,
                        ));
                    }
                    if s.generics.is_empty() {
                        self.structs.insert(
                            s.name.clone(),
                            StructInfo {
                                name: s.name.clone(),
                                fields: Vec::new(),
                            },
                        );
                    } else {
                        self.generic_structs.insert(s.name.clone(), s.clone());
                    }
                }
                Item::Enum(e) => {
                    if self.structs.contains_key(&e.name)
                        || self.enums.contains_key(&e.name)
                        || self.generic_structs.contains_key(&e.name)
                        || self.generic_enums.contains_key(&e.name)
                    {
                        return Err(Diagnostic::error(
                            format!("duplicate type definition '{}'", e.name),
                            e.span,
                        ));
                    }
                    if e.generics.is_empty() {
                        self.enums.insert(
                            e.name.clone(),
                            EnumInfo {
                                name: e.name.clone(),
                                variants: Vec::new(),
                            },
                        );
                    } else {
                        self.generic_enums.insert(e.name.clone(), e.clone());
                    }
                }
                Item::Trait(t) => {
                    if self.traits.contains_key(&t.name) {
                        return Err(Diagnostic::error(
                            format!("duplicate trait definition '{}'", t.name),
                            t.span,
                        ));
                    }
                    self.traits.insert(t.name.clone(), t.clone());
                }
                _ => {}
            }
        }

        // Pass 2: resolve non-generic structs, enums, fns, externs, and impl templates
        for item in &module.items {
            match item {
                Item::Struct(s) if s.generics.is_empty() => {
                    let mut fields = Vec::new();
                    let mut seen = BTreeSet::new();
                    for f in &s.fields {
                        if !seen.insert(f.name.clone()) {
                            return Err(Diagnostic::error(
                                format!("duplicate field '{}' in struct '{}'", f.name, s.name),
                                f.span,
                            ));
                        }
                        let ty = self.resolve_type(&f.ty)?;
                        self.register_generic_type(&ty);
                        fields.push((f.name.clone(), ty));
                    }
                    if let Some(info) = self.structs.get_mut(&s.name) {
                        info.fields = fields;
                    }
                }
                Item::Enum(e) if e.generics.is_empty() => {
                    let mut variants = Vec::new();
                    let mut seen = BTreeSet::new();
                    for v in &e.variants {
                        if !seen.insert(v.name.clone()) {
                            return Err(Diagnostic::error(
                                format!("duplicate variant '{}' in enum '{}'", v.name, e.name),
                                v.span,
                            ));
                        }
                        if matches!(v.name.as_str(), "Some" | "None" | "Ok" | "Err") {
                            return Err(Diagnostic::error(
                                format!(
                                    "variant name '{}' is reserved for built-in Option/Result",
                                    v.name
                                ),
                                v.span,
                            ));
                        }
                        let mut vfields = Vec::new();
                        for ft in &v.fields {
                            let ty = self.resolve_type(ft)?;
                            self.register_generic_type(&ty);
                            vfields.push(ty);
                        }
                        self.variant_to_enum.insert(v.name.clone(), e.name.clone());
                        variants.push(VariantInfo {
                            name: v.name.clone(),
                            fields: vfields,
                        });
                    }
                    if let Some(info) = self.enums.get_mut(&e.name) {
                        info.variants = variants;
                    }
                }
                Item::Enum(e) => {
                    for v in &e.variants {
                        self.variant_to_enum.insert(v.name.clone(), e.name.clone());
                    }
                }
                Item::Fn(f) => {
                    let fn_key = if let Some(ns) = &f.module_ns {
                        if self.mod_fns.contains_key(&(ns.clone(), f.name.clone())) {
                            return Err(Diagnostic::error(
                                format!(
                                    "duplicate function definition '{}' in module '{}'",
                                    f.name, ns
                                ),
                                f.span,
                            ));
                        }
                        if is_builtin_fn(&f.name) {
                            return Err(Diagnostic::error(
                                format!("cannot redefine built-in function '{}'", f.name),
                                f.span,
                            ));
                        }
                        // Dotted keys cannot be spelled by a local identifier.
                        let key = if ns.starts_with("std.") {
                            format!("{ns}.{}", f.name)
                        } else if self.fns.contains_key(&f.name)
                            || self.generic_fns.contains_key(&f.name)
                        {
                            format!("_kr_mod_{}_{}", sanitize_c_ident(ns), f.name)
                        } else {
                            f.name.clone()
                        };
                        self.mod_fns
                            .insert((ns.clone(), f.name.clone()), key.clone());
                        key
                    } else {
                        if self.fns.contains_key(&f.name)
                            || self.generic_fns.contains_key(&f.name)
                            || is_builtin_fn(&f.name)
                        {
                            return Err(Diagnostic::error(
                                format!("duplicate function definition '{}'", f.name),
                                f.span,
                            ));
                        }
                        f.name.clone()
                    };

                    let mut seen_params = BTreeSet::new();
                    for p in &f.params {
                        if !seen_params.insert(p.name.clone()) {
                            return Err(Diagnostic::error(
                                format!(
                                    "duplicate parameter '{}' in function '{}'",
                                    p.name, f.name
                                ),
                                p.span,
                            ));
                        }
                    }

                    if f.generics.is_empty() {
                        let mut params = Vec::new();
                        for p in &f.params {
                            let ty = self.resolve_type(&p.ty)?;
                            self.register_generic_type(&ty);
                            params.push((p.name.clone(), ty));
                        }
                        let ret = match &f.return_type {
                            Some(t) => {
                                let ty = self.resolve_type(t)?;
                                self.register_generic_type(&ty);
                                ty
                            }
                            None => Type::Unit,
                        };
                        if f.is_test {
                            if !params.is_empty() {
                                return Err(Diagnostic::error(
                                    format!("'@test' function '{}' cannot take parameters", f.name),
                                    f.span,
                                ));
                            }
                            let valid_test_ret = ret == Type::Unit
                                || matches!(
                                    &ret,
                                    Type::Result(ok, err)
                                        if **ok == Type::Unit
                                            && matches!(err.as_ref(), Type::Str | Type::OwnedString)
                                );
                            if !valid_test_ret {
                                return Err(Diagnostic::error(
                                    format!(
                                        "'@test' function '{}' must return '()' or 'Result[(), str/String]', found '{}'",
                                        f.name, ret
                                    ),
                                    f.span,
                                ));
                            }
                            self.test_fns.push(fn_key.clone());
                        }
                        self.fns.insert(
                            fn_key,
                            FnSig {
                                name: f.name.clone(),
                                is_unsafe: f.is_unsafe,
                                is_extern: false,
                                params,
                                return_type: ret,
                            },
                        );
                    } else {
                        if f.is_test {
                            return Err(Diagnostic::error(
                                format!(
                                    "'@test' function '{}' cannot have generic parameters",
                                    f.name
                                ),
                                f.span,
                            ));
                        }
                        self.generic_fns.insert(fn_key, f.clone());
                    }
                }
                Item::ExternBlock(ext) => {
                    for d in &ext.decls {
                        if self.fns.contains_key(&d.name)
                            || self.generic_fns.contains_key(&d.name)
                            || is_builtin_fn(&d.name)
                        {
                            return Err(Diagnostic::error(
                                format!("duplicate function definition '{}'", d.name),
                                d.span,
                            ));
                        }
                        let mut seen_params = BTreeSet::new();
                        let mut params = Vec::new();
                        for p in &d.params {
                            if !seen_params.insert(p.name.clone()) {
                                return Err(Diagnostic::error(
                                    format!(
                                        "duplicate parameter '{}' in extern function '{}'",
                                        p.name, d.name
                                    ),
                                    p.span,
                                ));
                            }
                            let ty = self.resolve_type(&p.ty)?;
                            self.register_generic_type(&ty);
                            params.push((p.name.clone(), ty));
                        }
                        let ret = match &d.return_type {
                            Some(t) => {
                                let ty = self.resolve_type(t)?;
                                self.register_generic_type(&ty);
                                ty
                            }
                            None => Type::Unit,
                        };
                        self.fns.insert(
                            d.name.clone(),
                            FnSig {
                                name: d.name.clone(),
                                is_unsafe: true,
                                is_extern: true,
                                params,
                                return_type: ret,
                            },
                        );
                        self.extern_fns.push(d.clone());
                    }
                }
                Item::Impl(imp) => {
                    if let Some(tname) = &imp.trait_name {
                        if !self.traits.contains_key(tname) {
                            return Err(Diagnostic::error(
                                format!("unknown trait '{}'", tname),
                                imp.span,
                            ));
                        }
                        self.trait_impls
                            .insert((tname.clone(), imp.target_name.clone()));
                    }
                    for m in &imp.methods {
                        self.method_templates.push(MethodTemplate {
                            impl_generics: imp.generics.clone(),
                            target_name: imp.target_name.clone(),
                            fn_def: m.clone(),
                        });
                    }
                }
                Item::Import(imp) => {
                    if imp.path.first().map(|s| s.as_str()) == Some("std") {
                        match imp.path.get(1).map(|s| s.as_str()) {
                            Some(m) if imp.path.len() == 2 && crate::stdlib::known(m) => {
                                if m == "ml" {
                                    self.needs_math = true;
                                    self.uses_ml = true;
                                }
                                self.std_modules.insert(m.to_string());
                                self.std_imports
                                    .entry(imp.span.id.file)
                                    .or_default()
                                    .insert(m.to_string());
                            }
                            _ => {
                                return Err(Diagnostic::error(
                                    format!(
                                        "unknown standard library module '{}'",
                                        imp.path.join(".")
                                    ),
                                    imp.span,
                                ));
                            }
                        }
                    }
                }
                Item::Trait(_) | Item::Struct(_) => {}
            }
        }

        // Validate non-generic trait impl completeness
        let impls: Vec<_> = module
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Impl(imp) => Some(imp.clone()),
                _ => None,
            })
            .collect();

        for imp in &impls {
            let mut seen_methods = BTreeSet::new();
            for m in &imp.methods {
                if !seen_methods.insert(m.name.clone()) {
                    return Err(Diagnostic::error(
                        format!(
                            "duplicate method '{}' in impl for '{}'",
                            m.name, imp.target_name
                        ),
                        m.span,
                    ));
                }
            }
            if let Some(tname) = &imp.trait_name {
                let Some(trait_def) = self.traits.get(tname).cloned() else {
                    continue;
                };
                if imp.generics.is_empty() && imp.target_args.is_empty() {
                    let target_ty = self.resolve_named_type(&imp.target_name, &[], imp.span)?;
                    self.verify_trait_impl(&trait_def, imp, &target_ty)?;
                } else {
                    self.verify_generic_trait_impl_shape(&trait_def, imp)?;
                }
            }
        }

        if let Some(main_sig) = self.fns.get("main") {
            let main_span = module
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Fn(f) if f.name == "main" && f.module_ns.is_none() => Some(f.span),
                    _ => None,
                })
                .unwrap_or_default();
            if !main_sig.params.is_empty() {
                return Err(Diagnostic::error(
                    "'main' function cannot take parameters",
                    main_span,
                ));
            }
            let valid_main_ret = matches!(main_sig.return_type, Type::Unit | Type::I64 | Type::I32)
                || matches!(
                    &main_sig.return_type,
                    Type::Result(ok, err)
                        if matches!(ok.as_ref(), Type::Unit | Type::I64 | Type::I32)
                            && matches!(err.as_ref(), Type::Str | Type::OwnedString)
                );
            if !valid_main_ret {
                return Err(Diagnostic::error(
                    format!(
                        "'main' must return '()', 'i32', 'i64', or Result[()/i32/i64, str/String], found '{}'",
                        main_sig.return_type
                    ),
                    main_span,
                ));
            }
        }

        Ok(())
    }

    pub(super) fn verify_trait_impl(
        &mut self,
        trait_def: &TraitDef,
        imp: &ImplDef,
        target_ty: &Type,
    ) -> Result<(), Diagnostic> {
        let saved_self = self.current_self_ty.replace(target_ty.clone());
        let result = (|| {
            for req in &trait_def.methods {
                let found = imp
                    .methods
                    .iter()
                    .find(|m| m.name == req.name)
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!(
                                "impl '{}' for '{}' is missing required method '{}'",
                                trait_def.name, imp.target_name, req.name
                            ),
                            imp.span,
                        )
                    })?;
                if found.receiver != req.receiver {
                    return Err(Diagnostic::error(
                        format!(
                            "method '{}' in impl '{}' has mismatched 'self' receiver",
                            req.name, trait_def.name
                        ),
                        found.span,
                    ));
                }
                if found.params.len() != req.params.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "method '{}' expects {} parameter(s), found {}",
                            req.name,
                            req.params.len(),
                            found.params.len()
                        ),
                        found.span,
                    ));
                }
                for (fp, rp) in found.params.iter().zip(req.params.iter()) {
                    let ft = self.resolve_type(&fp.ty)?;
                    let rt = self.resolve_type(&rp.ty)?;
                    if ft != rt {
                        return Err(Diagnostic::error(
                            format!(
                                "method '{}' parameter '{}' expected '{}', found '{}'",
                                req.name, fp.name, rt, ft
                            ),
                            fp.span,
                        ));
                    }
                }
                let fret = match &found.return_type {
                    Some(t) => self.resolve_type(t)?,
                    None => Type::Unit,
                };
                let rret = match &req.return_type {
                    Some(t) => self.resolve_type(t)?,
                    None => Type::Unit,
                };
                if fret != rret {
                    return Err(Diagnostic::error(
                        format!(
                            "method '{}' return type expected '{}', found '{}'",
                            req.name, rret, fret
                        ),
                        found.span,
                    ));
                }
            }
            Ok(())
        })();
        self.current_self_ty = saved_self;
        result
    }

    pub(super) fn verify_generic_trait_impl_shape(
        &self,
        trait_def: &TraitDef,
        imp: &ImplDef,
    ) -> Result<(), Diagnostic> {
        for req in &trait_def.methods {
            let found = imp
                .methods
                .iter()
                .find(|m| m.name == req.name)
                .ok_or_else(|| {
                    Diagnostic::error(
                        format!(
                            "impl '{}' for '{}' is missing required method '{}'",
                            trait_def.name, imp.target_name, req.name
                        ),
                        imp.span,
                    )
                })?;
            if found.receiver != req.receiver {
                return Err(Diagnostic::error(
                    format!(
                        "method '{}' in impl '{}' has mismatched 'self' receiver",
                        req.name, trait_def.name
                    ),
                    found.span,
                ));
            }
            if found.params.len() != req.params.len() {
                return Err(Diagnostic::error(
                    format!(
                        "method '{}' expects {} parameter(s), found {}",
                        req.name,
                        req.params.len(),
                        found.params.len()
                    ),
                    found.span,
                ));
            }
        }
        Ok(())
    }

    pub(super) fn check_module_bodies(&mut self, module: &Module) -> Result<(), Diagnostic> {
        for item in &module.items {
            match item {
                Item::Fn(f) if f.generics.is_empty() => {
                    let saved_ns =
                        std::mem::replace(&mut self.current_module_ns, f.module_ns.clone());
                    let c_name = f
                        .module_ns
                        .as_ref()
                        .and_then(|ns| self.mod_fns.get(&(ns.clone(), f.name.clone())).cloned())
                        .unwrap_or_else(|| f.name.clone());
                    let res = self.check_fn(f, None, BTreeMap::new(), c_name);
                    self.current_module_ns = saved_ns;
                    res?;
                }
                Item::Impl(imp) if imp.generics.is_empty() && imp.target_args.is_empty() => {
                    let target_ty = self.resolve_named_type(&imp.target_name, &[], imp.span)?;
                    let type_key = base_type_name(&target_ty);
                    for m in &imp.methods {
                        if m.generics.is_empty() {
                            let c_name = method_c_name(&type_key, &m.name);
                            self.check_fn(m, Some(target_ty.clone()), BTreeMap::new(), c_name)?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn check_fn(
        &mut self,
        f: &FnDef,
        self_ty: Option<Type>,
        subst: BTreeMap<String, Type>,
        c_name: String,
    ) -> Result<FnSig, Diagnostic> {
        let saved_subst = std::mem::replace(&mut self.current_type_subst, subst.clone());
        let saved_self = std::mem::replace(&mut self.current_self_ty, self_ty.clone());
        let saved_ret = self.current_return.clone();
        let saved_scopes = std::mem::take(&mut self.scopes);
        let saved_moves = std::mem::take(&mut self.moves);
        let saved_loop = std::mem::take(&mut self.loop_depth);
        let saved_unsafe = self.unsafe_depth;

        let mut params = Vec::new();
        for p in &f.params {
            let ty = self.resolve_type(&p.ty)?;
            self.register_generic_type(&ty);
            params.push((p.name.clone(), ty));
        }
        let ret = match &f.return_type {
            Some(t) => {
                let ty = self.resolve_type(t)?;
                self.register_generic_type(&ty);
                ty
            }
            None => Type::Unit,
        };

        let sig = FnSig {
            name: c_name.clone(),
            is_unsafe: f.is_unsafe,
            is_extern: false,
            params: params.clone(),
            return_type: ret.clone(),
        };

        if self.mono_fn_set.contains(&c_name) {
            self.current_type_subst = saved_subst;
            self.current_self_ty = saved_self;
            self.current_return = saved_ret;
            self.scopes = saved_scopes;
            self.moves = saved_moves;
            self.loop_depth = saved_loop;
            self.unsafe_depth = saved_unsafe;
            return Ok(sig);
        }
        self.mono_fn_set.insert(c_name.clone());

        // Monomorphization can recurse from within a closure or spawn. Its
        // body has its own capture boundary and cannot use the caller's region.
        let saved_closures = std::mem::take(&mut self.closure_captures);
        let saved_spawns = std::mem::take(&mut self.spawn_captures);
        let saved_regions = std::mem::take(&mut self.parallel_scopes);
        let saved_loans = std::mem::take(&mut self.parallel_borrows);
        self.current_return = ret.clone();
        self.unsafe_depth = if f.is_unsafe { 1 } else { 0 };
        self.push_scope();

        if let (Some(recv), Some(st)) = (f.receiver, &self_ty) {
            let (self_param_ty, is_mut) = match recv {
                ReceiverKind::Value { is_mut } => (st.clone(), is_mut),
                ReceiverKind::Ref { is_mut } => (
                    Type::Ref {
                        is_mut,
                        inner: Box::new(st.clone()),
                    },
                    false,
                ),
            };
            self.insert_var(
                "self".to_string(),
                VarInfo {
                    ty: self_param_ty,
                    is_mut,
                    id: LocalId::default(),
                    shared_borrows: 0,
                    mut_borrowed: false,
                    origin: Origin::Unknown,
                    has_captures: false,
                    is_borrowed_binding: false,
                },
            );
        }

        for (p, (_, ty)) in f.params.iter().zip(params.iter()) {
            self.insert_var(
                p.name.clone(),
                VarInfo {
                    ty: ty.clone(),
                    is_mut: p.is_mut,
                    id: LocalId::default(),
                    shared_borrows: 0,
                    mut_borrowed: false,
                    origin: Origin::Unknown,
                    has_captures: false,
                    is_borrowed_binding: false,
                },
            );
        }

        let saved_info = std::mem::take(&mut self.info);

        let result = self.check_block(&f.body);
        self.closure_captures = saved_closures;
        self.spawn_captures = saved_spawns;
        self.parallel_scopes = saved_regions;
        self.parallel_borrows = saved_loans;
        result?;
        self.pop_scope();

        let mut fn_info = std::mem::replace(&mut self.info, saved_info);

        let body = fn_info.lower(f.body.clone());
        let cfg = crate::cfg::ControlFlowGraph::build(&body);
        self.moves.check(&cfg)?;
        if ret != Type::Unit && cfg.can_fall_through() {
            self.current_type_subst = saved_subst;
            self.current_self_ty = saved_self;
            self.current_return = saved_ret;
            self.scopes = saved_scopes;
            self.moves = saved_moves;
            self.loop_depth = saved_loop;
            self.unsafe_depth = saved_unsafe;
            return Err(Diagnostic::error(
                format!(
                    "function '{}' must return '{}' on all control-flow paths",
                    f.name, ret
                ),
                f.span,
            ));
        }

        fn_info.drops =
            crate::drops::DropPlan::elaborate(&body, &fn_info, &self.structs, &self.enums);
        self.mono_fns.push(MonoFn {
            c_name,
            sig: sig.clone(),
            receiver: f.receiver,
            self_ty,
            body,
            cfg,
            type_subst: subst,
            info: fn_info,
        });

        self.current_type_subst = saved_subst;
        self.current_self_ty = saved_self;
        self.current_return = saved_ret;
        self.scopes = saved_scopes;
        self.moves = saved_moves;
        self.loop_depth = saved_loop;
        self.unsafe_depth = saved_unsafe;
        Ok(sig)
    }
}
