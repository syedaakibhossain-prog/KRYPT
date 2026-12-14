use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ast::*;
use crate::span::{Diagnostic, Span};
use crate::types::{sanitize_c_ident, EnumInfo, FnSig, StructInfo, Type, VariantInfo};

#[derive(Debug, Clone)]
pub enum CallTarget {
    Direct(String),
    FnValue,
    Method { c_name: String, receiver: ReceiverKind },
    DynMethod { trait_name: String, method: String },
    AssocFn { c_name: String },
    EnumVariant { enum_name: String, variant_name: String },
    Builtin(String),
}

#[derive(Debug, Clone)]
pub struct DynTraitMethod {
    pub name: String,
    pub receiver_mut: bool,
    pub params: Vec<Type>,
    pub return_type: Type,
}

#[derive(Debug, Clone, Default)]
pub struct FnTypeInfo {
    pub expr_types: HashMap<(usize, usize), Type>,
    pub let_types: HashMap<(usize, usize), Type>,
    pub call_targets: HashMap<(usize, usize), CallTarget>,
    pub struct_init_names: HashMap<(usize, usize), String>,
    pub enum_variant_types: HashMap<(usize, usize), String>,
    pub closure_ids: HashMap<(usize, usize), String>,
    pub fn_value_refs: HashMap<(usize, usize), String>,
    pub dyn_coercions: HashMap<(usize, usize), (String, String)>,
}

#[derive(Debug, Clone)]
pub struct ClosureDef {
    pub c_name: String,
    pub params: Vec<(String, Type)>,
    pub return_type: Type,
    pub captures: Vec<(String, Type)>,
    pub body: Expr,
    pub info: FnTypeInfo,
}

#[derive(Debug, Clone)]
pub struct CheckedModule {
    pub structs: BTreeMap<String, StructInfo>,
    pub enums: BTreeMap<String, EnumInfo>,
    pub fns: BTreeMap<String, FnSig>,
    pub extern_fns: Vec<ExternFnDecl>,
    pub mono_fns: Vec<MonoFn>,
    pub closures: Vec<ClosureDef>,
    pub fn_wrappers: BTreeMap<String, Type>,
    pub test_fns: Vec<String>,
    pub std_modules: BTreeSet<String>,
    pub option_types: BTreeSet<Type>,
    pub result_types: BTreeSet<(Type, Type)>,
    pub vec_types: BTreeSet<Type>,
    pub slice_types: BTreeSet<Type>,
    pub box_types: BTreeSet<Type>,
    pub hashmap_types: BTreeSet<(Type, Type)>,
    pub fn_types: BTreeSet<Type>,
    pub dyn_traits: BTreeMap<String, Vec<DynTraitMethod>>,
    pub dyn_vtable_impls: BTreeMap<(String, String), Type>,
}

#[derive(Debug, Clone)]
pub struct MonoFn {
    pub c_name: String,
    pub sig: FnSig,
    pub receiver: Option<ReceiverKind>,
    pub self_ty: Option<Type>,
    pub body: Vec<Stmt>,
    pub type_subst: BTreeMap<String, Type>,
    pub info: FnTypeInfo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OwnershipState {
    Owned,
    Moved(Span),
    MaybeMoved(Span),
}

#[derive(Debug, Clone)]
struct VarInfo {
    ty: Type,
    is_mut: bool,
    state: OwnershipState,
    shared_borrows: usize,
    mut_borrowed: bool,
    borrows_from: Option<(String, bool)>,
    has_captures: bool,
    is_borrowed_binding: bool,
}

#[derive(Debug, Clone)]
struct MethodTemplate {
    impl_generics: Vec<GenericParam>,
    target_name: String,
    fn_def: FnDef,
}

pub fn check(module: &Module) -> Result<CheckedModule, Diagnostic> {
    check_with_modules(module, &BTreeSet::new())
}

pub fn check_with_modules(
    module: &Module,
    module_aliases: &BTreeSet<String>,
) -> Result<CheckedModule, Diagnostic> {
    let mut checker = Checker {
        module_aliases: module_aliases.clone(),
        mod_fns: HashMap::new(),
        current_module_ns: None,
        structs: BTreeMap::new(),
        enums: BTreeMap::new(),
        fns: BTreeMap::new(),
        extern_fns: Vec::new(),
        generic_structs: BTreeMap::new(),
        generic_enums: BTreeMap::new(),
        generic_fns: BTreeMap::new(),
        traits: BTreeMap::new(),
        trait_impls: BTreeSet::new(),
        method_templates: Vec::new(),
        mono_fns: Vec::new(),
        mono_fn_set: BTreeSet::new(),
        closures: Vec::new(),
        fn_wrappers: BTreeMap::new(),
        test_fns: Vec::new(),
        std_modules: BTreeSet::new(),
        variant_to_enum: HashMap::new(),
        option_types: BTreeSet::new(),
        result_types: BTreeSet::new(),
        vec_types: BTreeSet::new(),
        slice_types: BTreeSet::new(),
        box_types: BTreeSet::new(),
        hashmap_types: BTreeSet::new(),
        fn_types: BTreeSet::new(),
        expr_types: HashMap::new(),
        let_types: HashMap::new(),
        call_targets: HashMap::new(),
        struct_init_names: HashMap::new(),
        enum_variant_types: HashMap::new(),
        closure_ids: HashMap::new(),
        fn_value_refs: HashMap::new(),
        dyn_coercions: HashMap::new(),
        dyn_traits: BTreeMap::new(),
        dyn_vtable_impls: BTreeMap::new(),
        scopes: Vec::new(),
        closure_captures: Vec::new(),
        current_return: Type::Unit,
        current_self_ty: None,
        current_type_subst: BTreeMap::new(),
        loop_depth: 0,
        unsafe_depth: 0,
    };

    checker.collect_definitions(module)?;
    checker.check_module_bodies(module)?;

    Ok(CheckedModule {
        structs: checker.structs,
        enums: checker.enums,
        fns: checker.fns,
        extern_fns: checker.extern_fns,
        mono_fns: checker.mono_fns,
        closures: checker.closures,
        fn_wrappers: checker.fn_wrappers,
        test_fns: checker.test_fns,
        std_modules: checker.std_modules,
        option_types: checker.option_types,
        result_types: checker.result_types,
        vec_types: checker.vec_types,
        slice_types: checker.slice_types,
        box_types: checker.box_types,
        hashmap_types: checker.hashmap_types,
        fn_types: checker.fn_types,
        dyn_traits: checker.dyn_traits,
        dyn_vtable_impls: checker.dyn_vtable_impls,
    })
}

struct Checker {
    module_aliases: BTreeSet<String>,
    mod_fns: HashMap<(String, String), String>,
    current_module_ns: Option<String>,
    structs: BTreeMap<String, StructInfo>,
    enums: BTreeMap<String, EnumInfo>,
    fns: BTreeMap<String, FnSig>,
    extern_fns: Vec<ExternFnDecl>,
    generic_structs: BTreeMap<String, StructDef>,
    generic_enums: BTreeMap<String, EnumDef>,
    generic_fns: BTreeMap<String, FnDef>,
    traits: BTreeMap<String, TraitDef>,
    trait_impls: BTreeSet<(String, String)>,
    method_templates: Vec<MethodTemplate>,
    mono_fns: Vec<MonoFn>,
    mono_fn_set: BTreeSet<String>,
    closures: Vec<ClosureDef>,
    fn_wrappers: BTreeMap<String, Type>,
    test_fns: Vec<String>,
    std_modules: BTreeSet<String>,
    variant_to_enum: HashMap<String, String>,
    option_types: BTreeSet<Type>,
    result_types: BTreeSet<(Type, Type)>,
    vec_types: BTreeSet<Type>,
    slice_types: BTreeSet<Type>,
    box_types: BTreeSet<Type>,
    hashmap_types: BTreeSet<(Type, Type)>,
    fn_types: BTreeSet<Type>,
    expr_types: HashMap<(usize, usize), Type>,
    let_types: HashMap<(usize, usize), Type>,
    call_targets: HashMap<(usize, usize), CallTarget>,
    struct_init_names: HashMap<(usize, usize), String>,
    enum_variant_types: HashMap<(usize, usize), String>,
    closure_ids: HashMap<(usize, usize), String>,
    fn_value_refs: HashMap<(usize, usize), String>,
    dyn_coercions: HashMap<(usize, usize), (String, String)>,
    dyn_traits: BTreeMap<String, Vec<DynTraitMethod>>,
    dyn_vtable_impls: BTreeMap<(String, String), Type>,
    scopes: Vec<HashMap<String, VarInfo>>,
    closure_captures: Vec<(usize, BTreeMap<String, Type>)>,
    current_return: Type,
    current_self_ty: Option<Type>,
    current_type_subst: BTreeMap<String, Type>,
    loop_depth: usize,
    unsafe_depth: usize,
}

impl Checker {
    fn collect_definitions(&mut self, module: &Module) -> Result<(), Diagnostic> {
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
                                format!("duplicate function definition '{}' in module '{}'", f.name, ns),
                                f.span,
                            ));
                        }
                        if is_builtin_fn(&f.name) {
                            return Err(Diagnostic::error(
                                format!("cannot redefine built-in function '{}'", f.name),
                                f.span,
                            ));
                        }
                        let key = if self.fns.contains_key(&f.name)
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
                                format!("duplicate parameter '{}' in function '{}'", p.name, f.name),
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
                                format!("'@test' function '{}' cannot have generic parameters", f.name),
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
                                    format!("duplicate parameter '{}' in extern function '{}'", p.name, d.name),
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
                            Some(m @ ("fs" | "io" | "env")) if imp.path.len() == 2 => {
                                self.std_modules.insert(m.to_string());
                            }
                            _ => {
                                return Err(Diagnostic::error(
                                    format!("unknown standard library module '{}'", imp.path.join(".")),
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
                        format!("duplicate method '{}' in impl for '{}'", m.name, imp.target_name),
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
            if !main_sig.params.is_empty() {
                return Err(Diagnostic::error(
                    "'main' function cannot take parameters in v0.3",
                    Span::default(),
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
                    Span::default(),
                ));
            }
        }

        Ok(())
    }

    fn verify_trait_impl(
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

    fn verify_generic_trait_impl_shape(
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

    fn resolve_type(&mut self, t: &TypeExpr) -> Result<Type, Diagnostic> {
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

    fn resolve_named_type(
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

    fn instantiate_generic_struct(
        &mut self,
        def: &StructDef,
        concrete_args: &[Type],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        if concrete_args.iter().any(|t| matches!(t, Type::TypeParam(_))) {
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

    fn instantiate_generic_enum(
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

    fn check_trait_bounds(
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

    fn register_generic_type(&mut self, ty: &Type) {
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
            Type::Fn { params, ret } => {
                for p in params {
                    self.register_generic_type(p);
                }
                self.register_generic_type(ret);
                self.fn_types.insert(ty.clone());
            }
            Type::Ref { inner, .. } | Type::RawPtr { inner, .. } => self.register_generic_type(inner),
            _ => {}
        }
    }

    fn check_module_bodies(&mut self, module: &Module) -> Result<(), Diagnostic> {
        for item in &module.items {
            match item {
                Item::Fn(f) if f.generics.is_empty() => {
                    let saved_ns = std::mem::replace(&mut self.current_module_ns, f.module_ns.clone());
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
                            self.check_fn(
                                m,
                                Some(target_ty.clone()),
                                BTreeMap::new(),
                                c_name,
                            )?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn check_fn(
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
        let saved_loop = self.loop_depth;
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
            self.loop_depth = saved_loop;
            self.unsafe_depth = saved_unsafe;
            return Ok(sig);
        }
        self.mono_fn_set.insert(c_name.clone());

        self.current_return = ret.clone();
        self.loop_depth = 0;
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
                    state: OwnershipState::Owned,
                    shared_borrows: 0,
                    mut_borrowed: false,
                    borrows_from: None,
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
                    state: OwnershipState::Owned,
                    shared_borrows: 0,
                    mut_borrowed: false,
                    borrows_from: None,
                    has_captures: false,
                    is_borrowed_binding: false,
                },
            );
        }

        let saved_expr_types = std::mem::take(&mut self.expr_types);
        let saved_let_types = std::mem::take(&mut self.let_types);
        let saved_call_targets = std::mem::take(&mut self.call_targets);
        let saved_struct_inits = std::mem::take(&mut self.struct_init_names);
        let saved_enum_variants = std::mem::take(&mut self.enum_variant_types);
        let saved_closure_ids = std::mem::take(&mut self.closure_ids);
        let saved_fn_value_refs = std::mem::take(&mut self.fn_value_refs);
        let saved_dyn_coercions = std::mem::take(&mut self.dyn_coercions);

        let returns_on_all_paths = self.check_block(&f.body)?;
        self.pop_scope();

        let fn_info = FnTypeInfo {
            expr_types: std::mem::replace(&mut self.expr_types, saved_expr_types),
            let_types: std::mem::replace(&mut self.let_types, saved_let_types),
            call_targets: std::mem::replace(&mut self.call_targets, saved_call_targets),
            struct_init_names: std::mem::replace(&mut self.struct_init_names, saved_struct_inits),
            enum_variant_types: std::mem::replace(&mut self.enum_variant_types, saved_enum_variants),
            closure_ids: std::mem::replace(&mut self.closure_ids, saved_closure_ids),
            fn_value_refs: std::mem::replace(&mut self.fn_value_refs, saved_fn_value_refs),
            dyn_coercions: std::mem::replace(&mut self.dyn_coercions, saved_dyn_coercions),
        };

        if ret != Type::Unit && !returns_on_all_paths {
            self.current_type_subst = saved_subst;
            self.current_self_ty = saved_self;
            self.current_return = saved_ret;
            self.scopes = saved_scopes;
            self.loop_depth = saved_loop;
            self.unsafe_depth = saved_unsafe;
            return Err(Diagnostic::error(
                format!("function '{}' must return '{}' on all control-flow paths", f.name, ret),
                f.span,
            ));
        }

        self.mono_fns.push(MonoFn {
            c_name,
            sig: sig.clone(),
            receiver: f.receiver,
            self_ty,
            body: f.body.clone(),
            type_subst: subst,
            info: fn_info,
        });

        self.current_type_subst = saved_subst;
        self.current_self_ty = saved_self;
        self.current_return = saved_ret;
        self.scopes = saved_scopes;
        self.loop_depth = saved_loop;
        self.unsafe_depth = saved_unsafe;
        Ok(sig)
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        if let Some(scope) = self.scopes.pop() {
            for (_, info) in scope {
                if let Some((owner_name, is_mut_borrow)) = info.borrows_from {
                    self.release_borrow(&owner_name, is_mut_borrow);
                }
            }
        }
    }

    fn insert_var(&mut self, name: String, info: VarInfo) {
        if let Some(scope) = self.scopes.last_mut() {
            if let Some(old) = scope.insert(name, info) {
                if let Some((owner_name, is_mut)) = old.borrows_from {
                    self.release_borrow(&owner_name, is_mut);
                }
            }
        }
    }

    fn lookup_var(&self, name: &str) -> Option<&VarInfo> {
        self.lookup_var_with_depth(name).map(|(info, _)| info)
    }

    fn lookup_var_with_depth(&self, name: &str) -> Option<(&VarInfo, usize)> {
        for (idx, scope) in self.scopes.iter().enumerate().rev() {
            if let Some(info) = scope.get(name) {
                return Some((info, idx));
            }
        }
        None
    }

    fn lookup_var_mut(&mut self, name: &str) -> Option<&mut VarInfo> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(info) = scope.get_mut(name) {
                return Some(info);
            }
        }
        None
    }

    fn release_borrow(&mut self, owner_name: &str, is_mut_borrow: bool) {
        if let Some(owner) = self.lookup_var_mut(owner_name) {
            if is_mut_borrow {
                owner.mut_borrowed = false;
            } else {
                owner.shared_borrows = owner.shared_borrows.saturating_sub(1);
            }
        }
    }

    fn check_block(&mut self, stmts: &[Stmt]) -> Result<bool, Diagnostic> {
        self.push_scope();
        let mut diverges = false;
        for stmt in stmts {
            if diverges {
                self.check_stmt(stmt)?;
            } else if self.check_stmt(stmt)? {
                diverges = true;
            }
        }
        self.pop_scope();
        Ok(diverges)
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Result<bool, Diagnostic> {
        match &stmt.kind {
            StmtKind::Let {
                name,
                is_mut,
                ty,
                value,
            } => {
                let annotated = match ty {
                    Some(te) => {
                        let resolved = self.resolve_type(te)?;
                        self.register_generic_type(&resolved);
                        Some(resolved)
                    }
                    None => None,
                };

                let mut borrows_from = None;
                let val_ty = if let ExprKind::Borrow {
                    is_mut: borrow_mut,
                    expr: inner,
                } = &value.kind
                {
                    if let Some(Type::Slice(elem)) = &annotated {
                        if !*borrow_mut {
                            let inner_ty = self.check_expr_borrow_read(inner)?;
                            match inner_ty {
                                Type::Vec(velem) if &velem == elem => {
                                    let sl = Type::Slice(elem.clone());
                                    self.record_expr_type(value.span, sl.clone());
                                    sl
                                }
                                _ => {
                                    return Err(Diagnostic::error(
                                        format!("cannot borrow '{}' as slice '&[{}]'", inner_ty, elem),
                                        value.span,
                                    ));
                                }
                            }
                        } else {
                            return Err(Diagnostic::error(
                                "mutable slices '&mut [T]' are not supported in v0.2",
                                value.span,
                            ));
                        }
                    } else {
                        let inner_ty = self.check_persistent_borrow(
                            inner,
                            *borrow_mut,
                            value.span,
                            &mut borrows_from,
                        )?;
                        let ref_ty = Type::Ref {
                            is_mut: *borrow_mut,
                            inner: Box::new(inner_ty),
                        };
                        self.record_expr_type(value.span, ref_ty.clone());
                        ref_ty
                    }
                } else {
                    self.check_expr(value, annotated.as_ref())?
                };

                let final_ty = if let Some(expected) = annotated {
                    self.expect_or_coerce(&expected, &val_ty, value.span)?;
                    expected
                } else {
                    if val_ty == Type::Never {
                        return Err(Diagnostic::error(
                            "cannot infer type from diverging expression",
                            value.span,
                        ));
                    }
                    val_ty
                };

                self.register_generic_type(&final_ty);
                self.let_types
                    .insert((stmt.span.start, stmt.span.end), final_ty.clone());

                let has_captures = self.expr_has_captures(value);
                self.insert_var(
                    name.clone(),
                    VarInfo {
                        ty: final_ty,
                        is_mut: *is_mut,
                        state: OwnershipState::Owned,
                        shared_borrows: 0,
                        mut_borrowed: false,
                        borrows_from,
                        has_captures,
                        is_borrowed_binding: false,
                    },
                );
                Ok(false)
            }
            StmtKind::Assign { target, op, value } => {
                self.check_assign(target, *op, value, stmt.span)?;
                Ok(false)
            }
            StmtKind::Return(expr_opt) => {
                let expected = self.current_return.clone();
                match expr_opt {
                    Some(expr) => {
                        if let ExprKind::Borrow { expr: inner, .. } = &expr.kind {
                            if matches!(inner.kind, ExprKind::Var(_)) {
                                return Err(Diagnostic::error(
                                    "cannot return a reference to a local variable",
                                    expr.span,
                                )
                                .with_hint("return an owned value instead of '&'"));
                            }
                        }
                        let ty = self.check_expr(expr, Some(&expected))?;
                        self.expect_or_coerce(&expected, &ty, expr.span)?;
                        if self.expr_has_captures(expr) {
                            return Err(Diagnostic::error(
                                "cannot return a closure that captures local variables",
                                expr.span,
                            ));
                        }
                    }
                    None => {
                        if expected != Type::Unit {
                            return Err(Diagnostic::error(
                                format!("expected return value of type '{}'", expected),
                                stmt.span,
                            ));
                        }
                    }
                }
                Ok(true)
            }
            StmtKind::Break => {
                if self.loop_depth == 0 {
                    return Err(Diagnostic::error("'break' used outside of a loop", stmt.span));
                }
                Ok(true)
            }
            StmtKind::Continue => {
                if self.loop_depth == 0 {
                    return Err(Diagnostic::error(
                        "'continue' used outside of a loop",
                        stmt.span,
                    ));
                }
                Ok(true)
            }
            StmtKind::Unsafe { body } => {
                self.unsafe_depth += 1;
                let res = self.check_block(body);
                self.unsafe_depth -= 1;
                res
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut all_return = else_body.is_some();
                let base_snapshot = self.snapshot_states();
                let mut merged_states = base_snapshot.clone();

                for (cond, body) in branches {
                    let cond_ty = self.check_expr(cond, Some(&Type::Bool))?;
                    self.expect_type(&Type::Bool, &cond_ty, cond.span)?;

                    self.restore_states(&base_snapshot);
                    let branch_div = self.check_block(body)?;
                    if !branch_div {
                        all_return = false;
                        self.merge_states(&mut merged_states);
                    }
                }

                if let Some(ebody) = else_body {
                    self.restore_states(&base_snapshot);
                    let else_div = self.check_block(ebody)?;
                    if !else_div {
                        all_return = false;
                        self.merge_states(&mut merged_states);
                    }
                }

                self.restore_states(&merged_states);
                Ok(all_return)
            }
            StmtKind::While { cond, body } => {
                let cond_ty = self.check_expr(cond, Some(&Type::Bool))?;
                self.expect_type(&Type::Bool, &cond_ty, cond.span)?;
                let pre_loop_states = self.snapshot_states();
                self.loop_depth += 1;
                let body_div = self.check_block(body)?;
                self.loop_depth -= 1;
                if !body_div {
                    self.ensure_no_moved_in_loop(&pre_loop_states, stmt.span)?;
                }
                Ok(false)
            }
            StmtKind::For { var, iter, body } => {
                let mut col_borrow_owner: Option<String> = None;
                let elem_ty = match iter {
                    ForIter::Range { start, end, .. } => {
                        let start_ty = self.check_expr(start, Some(&Type::I64))?;
                        self.expect_type(&Type::I64, &start_ty, start.span)?;
                        let end_ty = self.check_expr(end, Some(&Type::I64))?;
                        self.expect_type(&Type::I64, &end_ty, end.span)?;
                        Type::I64
                    }
                    ForIter::Expr(col) => {
                        let col_ty = self.check_expr_borrow_read(col)?;
                        if let ExprKind::Var(cname) = &col.kind {
                            if let Some(info) = self.lookup_var_mut(cname) {
                                info.shared_borrows += 1;
                                col_borrow_owner = Some(cname.clone());
                            }
                        } else if matches!(col.kind, ExprKind::SelfVal) {
                            if let Some(info) = self.lookup_var_mut("self") {
                                info.shared_borrows += 1;
                                col_borrow_owner = Some("self".to_string());
                            }
                        }
                        let base = match &col_ty {
                            Type::Ref { inner, .. } => inner.as_ref(),
                            other => other,
                        };
                        match base {
                            Type::Vec(elem) | Type::Slice(elem) => {
                                if !elem.is_copy() {
                                    if let Some(owner) = &col_borrow_owner {
                                        self.release_borrow(owner, false);
                                    }
                                    return Err(Diagnostic::error(
                                        format!(
                                            "cannot iterate by value over non-Copy element type '{}'",
                                            elem
                                        ),
                                        col.span,
                                    ));
                                }
                                (**elem).clone()
                            }
                            other => {
                                if let Some(owner) = &col_borrow_owner {
                                    self.release_borrow(owner, false);
                                }
                                return Err(Diagnostic::error(
                                    format!("cannot iterate over type '{}'", other),
                                    col.span,
                                ));
                            }
                        }
                    }
                };

                let pre_loop_states = self.snapshot_states();
                self.push_scope();
                self.insert_var(
                    var.clone(),
                    VarInfo {
                        ty: elem_ty,
                        is_mut: false,
                        state: OwnershipState::Owned,
                        shared_borrows: 0,
                        mut_borrowed: false,
                        borrows_from: col_borrow_owner.map(|o| (o, false)),
                        has_captures: false,
                        is_borrowed_binding: false,
                    },
                );
                self.loop_depth += 1;
                let res = self.check_block(body);
                self.loop_depth -= 1;
                self.pop_scope();
                let body_div = res?;
                if !body_div {
                    self.ensure_no_moved_in_loop(&pre_loop_states, stmt.span)?;
                }
                Ok(false)
            }
            StmtKind::Match { scrutinee, arms } => {
                if arms.is_empty() {
                    return Err(Diagnostic::error(
                        "match statement must have at least one 'case' arm",
                        stmt.span,
                    ));
                }
                let scrut_ty = self.check_expr_borrow_read(scrutinee)?;
                let mut all_return = self.is_match_exhaustive(&scrut_ty, arms);
                let base_snapshot = self.snapshot_states();
                let mut merged_states = base_snapshot.clone();

                for arm in arms {
                    self.restore_states(&base_snapshot);
                    self.push_scope();
                    self.bind_pattern(&arm.pattern, &scrut_ty, arm.span)?;
                    let arm_div = self.check_block(&arm.body)?;
                    self.pop_scope();
                    if !arm_div {
                        all_return = false;
                        self.merge_states(&mut merged_states);
                    }
                }
                self.restore_states(&merged_states);
                Ok(all_return)
            }
            StmtKind::Expr(expr) => {
                self.check_expr(expr, None)?;
                Ok(false)
            }
        }
    }

    fn bind_pattern(
        &mut self,
        pattern: &Pattern,
        scrut_ty: &Type,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let base_ty = match scrut_ty {
            Type::Ref { inner, .. } => inner.as_ref(),
            other => other,
        };
        match pattern {
            Pattern::Wildcard => Ok(()),
            Pattern::Int(_) => {
                if !base_ty.is_integer() {
                    return Err(Diagnostic::error(
                        format!("cannot match integer pattern against '{}'", base_ty),
                        span,
                    ));
                }
                Ok(())
            }
            Pattern::Bool(_) => {
                if *base_ty != Type::Bool {
                    return Err(Diagnostic::error(
                        format!("cannot match bool pattern against '{}'", base_ty),
                        span,
                    ));
                }
                Ok(())
            }
            Pattern::Str(_) => {
                if *base_ty != Type::Str && *base_ty != Type::OwnedString {
                    return Err(Diagnostic::error(
                        format!("cannot match string pattern against '{}'", base_ty),
                        span,
                    ));
                }
                Ok(())
            }
            Pattern::Ident(name) => {
                if name == "None" {
                    if !matches!(base_ty, Type::Option(_)) {
                        return Err(Diagnostic::error(
                            format!("'None' pattern requires Option[...], found '{}'", base_ty),
                            span,
                        ));
                    }
                    return Ok(());
                }
                if let Type::Enum(ename) = base_ty {
                    if let Some(einfo) = self.enums.get(ename) {
                        if let Some(v) = einfo.variants.iter().find(|v| &v.name == name) {
                            if !v.fields.is_empty() {
                                return Err(Diagnostic::error(
                                    format!(
                                        "variant '{}' expects {} field(s) in pattern",
                                        name,
                                        v.fields.len()
                                    ),
                                    span,
                                ));
                            }
                            return Ok(());
                        }
                    }
                }
                let is_borrowed_binding = !base_ty.is_copy();
                self.insert_var(
                    name.clone(),
                    VarInfo {
                        ty: base_ty.clone(),
                        is_mut: false,
                        state: OwnershipState::Owned,
                        shared_borrows: 0,
                        mut_borrowed: false,
                        borrows_from: None,
                        has_captures: false,
                        is_borrowed_binding,
                    },
                );
                Ok(())
            }
            Pattern::Variant { name, bindings } => match (name.as_str(), base_ty) {
                ("Some", Type::Option(inner)) => {
                    if bindings.len() != 1 {
                        return Err(Diagnostic::error(
                            "Some(...) pattern expects 1 binding",
                            span,
                        ));
                    }
                    self.insert_binding(&bindings[0], (**inner).clone());
                    Ok(())
                }
                ("Ok", Type::Result(ok, _)) => {
                    if bindings.len() != 1 {
                        return Err(Diagnostic::error("Ok(...) pattern expects 1 binding", span));
                    }
                    self.insert_binding(&bindings[0], (**ok).clone());
                    Ok(())
                }
                ("Err", Type::Result(_, err)) => {
                    if bindings.len() != 1 {
                        return Err(Diagnostic::error(
                            "Err(...) pattern expects 1 binding",
                            span,
                        ));
                    }
                    self.insert_binding(&bindings[0], (**err).clone());
                    Ok(())
                }
                (_, Type::Enum(ename)) => {
                    let einfo = self.enums.get(ename).cloned().ok_or_else(|| {
                        Diagnostic::error(format!("unknown enum '{}'", ename), span)
                    })?;
                    let variant = einfo
                        .variants
                        .iter()
                        .find(|v| &v.name == name)
                        .ok_or_else(|| {
                            Diagnostic::error(
                                format!("enum '{}' has no variant '{}'", ename, name),
                                span,
                            )
                        })?;
                    if bindings.len() != variant.fields.len() {
                        return Err(Diagnostic::error(
                            format!(
                                "variant '{}' has {} field(s), but pattern binds {}",
                                name,
                                variant.fields.len(),
                                bindings.len()
                            ),
                            span,
                        ));
                    }
                    for (b, fty) in bindings.iter().zip(variant.fields.iter()) {
                        self.insert_binding(b, fty.clone());
                    }
                    Ok(())
                }
                _ => Err(Diagnostic::error(
                    format!("variant pattern '{}(...)' does not match '{}'", name, base_ty),
                    span,
                )),
            },
        }
    }

    fn insert_binding(&mut self, name: &str, ty: Type) {
        if name == "_" {
            return;
        }
        let is_borrowed_binding = !ty.is_copy();
        self.insert_var(
            name.to_string(),
            VarInfo {
                ty,
                is_mut: false,
                state: OwnershipState::Owned,
                shared_borrows: 0,
                mut_borrowed: false,
                borrows_from: None,
                has_captures: false,
                is_borrowed_binding,
            },
        );
    }

    fn check_assign(
        &mut self,
        target: &AssignTarget,
        op: AssignOp,
        value: &Expr,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let target_ty = match target {
            AssignTarget::Var(name) => {
                let info = self.lookup_var(name).cloned().ok_or_else(|| {
                    Diagnostic::error(format!("cannot find variable '{}' in scope", name), span)
                })?;
                if !info.is_mut {
                    return Err(Diagnostic::error(
                        format!("cannot assign to immutable variable '{}'", name),
                        span,
                    )
                    .with_hint(format!("declare it with 'let mut {}'", name)));
                }
                if info.shared_borrows > 0 || info.mut_borrowed {
                    return Err(Diagnostic::error(
                        format!("cannot assign to '{}' because it is currently borrowed", name),
                        span,
                    ));
                }
                if op != AssignOp::Assign {
                    self.ensure_usable(name, span)?;
                }
                info.ty
            }
            AssignTarget::Deref(name) => {
                self.ensure_usable(name, span)?;
                let info = self.lookup_var(name).cloned().ok_or_else(|| {
                    Diagnostic::error(format!("cannot find reference '{}'", name), span)
                })?;
                match info.ty {
                    Type::Ref { is_mut: true, inner } => (*inner).clone(),
                    Type::Ref { is_mut: false, .. } => {
                        return Err(Diagnostic::error(
                            format!("cannot assign through immutable reference '&' '{}'", name),
                            span,
                        ));
                    }
                    Type::Box(inner) => {
                        if !info.is_mut {
                            return Err(Diagnostic::error(
                                format!("cannot mutate immutable Box '{}'", name),
                                span,
                            ));
                        }
                        (*inner).clone()
                    }
                    Type::RawPtr { is_mut: true, inner } => {
                        if self.unsafe_depth == 0 {
                            return Err(Diagnostic::error(
                                "dereferencing raw pointer '*mut' requires an 'unsafe:' block",
                                span,
                            ));
                        }
                        (*inner).clone()
                    }
                    Type::RawPtr { is_mut: false, .. } => {
                        return Err(Diagnostic::error(
                            format!("cannot assign through const raw pointer '*{}'", name),
                            span,
                        ));
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot dereference non-reference type '{}'", other),
                            span,
                        ));
                    }
                }
            }
            AssignTarget::Field { object, field } => {
                let obj_ty = self.check_expr_borrow_read(object)?;
                let base_ty = peel_ref_or_box(&obj_ty);
                let field_ty = match base_ty {
                    Type::Struct(sname) => self
                        .structs
                        .get(sname)
                        .and_then(|s| s.fields.iter().find(|(n, _)| n == field))
                        .map(|(_, t)| t.clone())
                        .ok_or_else(|| {
                            Diagnostic::error(
                                format!("struct '{}' has no field '{}'", sname, field),
                                span,
                            )
                        })?,
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot access field '{}' on type '{}'", field, other),
                            span,
                        ));
                    }
                };
                self.ensure_mut_receiver(object, &format!("field '{}'", field), span)?;
                field_ty
            }
            AssignTarget::Index { target, index } => {
                let idx_ty = self.check_expr(index, Some(&Type::I64))?;
                if !idx_ty.is_integer() {
                    return Err(Diagnostic::error(
                        format!("index must be an integer, found '{}'", idx_ty),
                        index.span,
                    ));
                }
                if let ExprKind::Var(name) = &target.kind {
                    let info = self.lookup_var(name).cloned().ok_or_else(|| {
                        Diagnostic::error(format!("cannot find variable '{}'", name), target.span)
                    })?;
                    self.ensure_usable(name, target.span)?;
                    match &info.ty {
                        Type::Ref { is_mut: true, .. } => {}
                        Type::Ref { is_mut: false, .. } => {
                            return Err(Diagnostic::error(
                                "cannot mutate Vec through immutable reference",
                                span,
                            ));
                        }
                        Type::Slice(_) => {
                            return Err(Diagnostic::error(
                                "cannot mutate elements of immutable slice '&[T]'",
                                span,
                            ));
                        }
                        _ => {
                            if !info.is_mut {
                                return Err(Diagnostic::error(
                                    format!("cannot mutate immutable Vec '{}'", name),
                                    span,
                                ));
                            }
                        }
                    }
                }
                let t_ty = self.check_expr_borrow_read(target)?;
                if !matches!(target.kind, ExprKind::Var(_)) {
                    self.ensure_mut_receiver(target, "Vec", span)?;
                }
                match peel_ref(&t_ty) {
                    Type::Vec(elem) => (**elem).clone(),
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot index-assign into type '{}'", other),
                            target.span,
                        ));
                    }
                }
            }
        };

        let val_ty = self.check_expr(value, Some(&target_ty))?;
        self.expect_or_coerce(&target_ty, &val_ty, value.span)?;
        if op != AssignOp::Assign && !target_ty.is_numeric() {
            return Err(Diagnostic::error(
                format!(
                    "compound assignment requires numeric type, found '{}'",
                    target_ty
                ),
                span,
            ));
        }

        if let AssignTarget::Var(name) = target {
            if op == AssignOp::Assign {
                let has_cap = self.expr_has_captures(value);
                if let Some(info) = self.lookup_var_mut(name) {
                    info.state = OwnershipState::Owned;
                    info.has_captures = has_cap;
                }
            }
        }
        Ok(())
    }

    fn ensure_no_moved_in_loop(
        &self,
        pre_loop: &[HashMap<String, OwnershipState>],
        span: Span,
    ) -> Result<(), Diagnostic> {
        for (scope, pre_scope) in self.scopes.iter().zip(pre_loop.iter()) {
            for (name, pre_state) in pre_scope {
                if *pre_state == OwnershipState::Owned {
                    if let Some(var) = scope.get(name) {
                        if let OwnershipState::Moved(mv) | OwnershipState::MaybeMoved(mv) = var.state {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot move outer variable '{}' inside a loop (moved at line {})",
                                    name, mv.line
                                ),
                                span,
                            )
                            .with_hint("clone or borrow the value inside the loop, or reassign it before the iteration ends"));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn is_match_exhaustive(&self, scrut_ty: &Type, arms: &[MatchArm]) -> bool {
        let base_ty = match scrut_ty {
            Type::Ref { inner, .. } => inner.as_ref(),
            other => other,
        };
        let mut seen_variants = BTreeSet::new();
        let mut seen_bools = (false, false);

        for arm in arms {
            match &arm.pattern {
                Pattern::Wildcard => return true,
                Pattern::Bool(b) => {
                    if *b {
                        seen_bools.1 = true;
                    } else {
                        seen_bools.0 = true;
                    }
                }
                Pattern::Ident(name) => {
                    if name == "None" && matches!(base_ty, Type::Option(_)) {
                        seen_variants.insert("None".to_string());
                    } else if let Type::Enum(ename) = base_ty {
                        if self
                            .enums
                            .get(ename)
                            .map_or(false, |e| e.variants.iter().any(|v| &v.name == name))
                        {
                            seen_variants.insert(name.clone());
                        } else {
                            return true;
                        }
                    } else {
                        return true;
                    }
                }
                Pattern::Variant { name, .. } => {
                    seen_variants.insert(name.clone());
                }
                Pattern::Int(_) | Pattern::Str(_) => {}
            }
        }

        match base_ty {
            Type::Bool => seen_bools.0 && seen_bools.1,
            Type::Option(_) => seen_variants.contains("Some") && seen_variants.contains("None"),
            Type::Result(_, _) => seen_variants.contains("Ok") && seen_variants.contains("Err"),
            Type::Enum(ename) => self.enums.get(ename).map_or(false, |e| {
                !e.variants.is_empty() && e.variants.iter().all(|v| seen_variants.contains(&v.name))
            }),
            _ => false,
        }
    }

    fn check_persistent_borrow(
        &mut self,
        inner: &Expr,
        is_mut: bool,
        span: Span,
        out_owner: &mut Option<(String, bool)>,
    ) -> Result<Type, Diagnostic> {
        let mut cur = inner;
        let root_name = loop {
            match &cur.kind {
                ExprKind::Var(n) => break Some(n.clone()),
                ExprKind::SelfVal => break Some("self".to_string()),
                ExprKind::Field { object, .. } => cur = object.as_ref(),
                ExprKind::Deref(ptr) => cur = ptr.as_ref(),
                _ => break None,
            }
        };

        let Some(name) = root_name else {
            return Err(Diagnostic::error(
                "persistent borrows '&var' / '&mut var' must target a variable, field, or dereference",
                span,
            ));
        };

        if matches!(inner.kind, ExprKind::Var(_) | ExprKind::SelfVal) {
            self.ensure_usable(&name, span)?;
            let info = self.lookup_var(&name).cloned().ok_or_else(|| {
                Diagnostic::error(format!("cannot find variable '{}'", name), span)
            })?;
            if is_mut {
                if !info.is_mut {
                    return Err(Diagnostic::error(
                        format!("cannot borrow immutable variable '{}' as mutable", name),
                        span,
                    )
                    .with_hint(format!("declare it with 'let mut {}'", name)));
                }
                if info.mut_borrowed || info.shared_borrows > 0 {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot borrow '{}' as mutable because it is already borrowed",
                            name
                        ),
                        span,
                    ));
                }
                if let Some(v) = self.lookup_var_mut(&name) {
                    v.mut_borrowed = true;
                }
            } else {
                if info.mut_borrowed {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot borrow '{}' as immutable because it is also borrowed as mutable",
                            name
                        ),
                        span,
                    ));
                }
                if let Some(v) = self.lookup_var_mut(&name) {
                    v.shared_borrows += 1;
                }
            }
            *out_owner = Some((name, is_mut));
            self.record_expr_type(inner.span, info.ty.clone());
            return Ok(info.ty);
        }

        // Field or Deref persistent borrow (e.g. `let r = &user.name` or `let r = &*tail`)
        let target_ty = self.check_expr_borrow_read(inner)?;
        if is_mut {
            self.ensure_mut_receiver(inner, &target_ty.to_string(), span)?;
        }
        let track_root = {
            if let Some(info) = self.lookup_var(&name) {
                !matches!(info.ty, Type::Ref { .. })
            } else {
                false
            }
        };
        if track_root {
            if let Some(v) = self.lookup_var_mut(&name) {
                if is_mut {
                    if v.mut_borrowed || v.shared_borrows > 0 {
                        return Err(Diagnostic::error(
                            format!("cannot borrow '{}' as mutable because it is already borrowed", name),
                            span,
                        ));
                    }
                    v.mut_borrowed = true;
                } else {
                    if v.mut_borrowed {
                        return Err(Diagnostic::error(
                            format!("cannot borrow '{}' as immutable because it is also borrowed as mutable", name),
                            span,
                        ));
                    }
                    v.shared_borrows += 1;
                }
                *out_owner = Some((name, is_mut));
            }
        }
        Ok(target_ty)
    }

    fn check_expr_borrow_read(&mut self, expr: &Expr) -> Result<Type, Diagnostic> {
        match &expr.kind {
            ExprKind::Var(name) => {
                self.ensure_usable(name, expr.span)?;
                let (ty, depth, mut_borrowed) = {
                    let (info, d) = self.lookup_var_with_depth(name).ok_or_else(|| {
                        Diagnostic::error(format!("cannot find variable '{}'", name), expr.span)
                    })?;
                    (info.ty.clone(), d, info.mut_borrowed)
                };
                if mut_borrowed {
                    return Err(Diagnostic::error(
                        format!("cannot read '{}' while it is mutably borrowed", name),
                        expr.span,
                    ));
                }
                self.record_capture_if_outer(name, &ty, depth, expr.span)?;
                self.record_expr_type(expr.span, ty.clone());
                Ok(ty)
            }
            ExprKind::SelfVal => {
                self.ensure_usable("self", expr.span)?;
                let info = self.lookup_var("self").ok_or_else(|| {
                    Diagnostic::error("'self' used outside of a method", expr.span)
                })?;
                let ty = info.ty.clone();
                self.record_expr_type(expr.span, ty.clone());
                Ok(ty)
            }
            ExprKind::Field { object, field } => {
                self.check_field_access(object, field, expr.span, true)
            }
            ExprKind::Deref(inner) => {
                let inner_ty = self.check_expr_borrow_read(inner)?;
                let pointee = match inner_ty {
                    Type::Ref { inner: p, .. } | Type::Box(p) => *p,
                    Type::RawPtr { inner: p, .. } => {
                        if self.unsafe_depth == 0 {
                            return Err(Diagnostic::error(
                                "dereference of raw pointer requires an 'unsafe:' block",
                                expr.span,
                            ));
                        }
                        *p
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot dereference non-pointer type '{}'", other),
                            expr.span,
                        ));
                    }
                };
                self.register_generic_type(&pointee);
                self.record_expr_type(expr.span, pointee.clone());
                Ok(pointee)
            }
            _ => self.check_expr(expr, None),
        }
    }

    fn check_expr(&mut self, expr: &Expr, expected: Option<&Type>) -> Result<Type, Diagnostic> {
        let ty = match &expr.kind {
            ExprKind::Int(_) => match expected {
                Some(exp) if exp.is_integer() => exp.clone(),
                _ => Type::I64,
            },
            ExprKind::Float(_) => {
                if matches!(expected, Some(Type::F32)) {
                    Type::F32
                } else {
                    Type::F64
                }
            }
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::Str(_) => Type::Str,
            ExprKind::Unit => Type::Unit,
            ExprKind::SelfVal => self.consume_var("self", expr.span)?,
            ExprKind::VecLit(elements) => {
                let elem_exp = match expected {
                    Some(Type::Vec(e)) => Some(e.as_ref()),
                    _ => None,
                };
                if elements.is_empty() {
                    let elem_ty = elem_exp.cloned().ok_or_else(|| {
                        Diagnostic::error(
                            "cannot infer type of empty Vec '[]'; add annotation like ': Vec[i64]'",
                            expr.span,
                        )
                    })?;
                    let vty = Type::Vec(Box::new(elem_ty));
                    self.register_generic_type(&vty);
                    vty
                } else {
                    let first_ty = self.check_expr(&elements[0], elem_exp)?;
                    let elem_ty = if let Some(exp) = elem_exp {
                        if Self::is_dyn_ref_type(exp) {
                            self.expect_or_coerce(exp, &first_ty, elements[0].span)?;
                            exp.clone()
                        } else {
                            first_ty
                        }
                    } else {
                        first_ty
                    };
                    for el in &elements[1..] {
                        let ety = self.check_expr(el, Some(&elem_ty))?;
                        self.expect_or_coerce(&elem_ty, &ety, el.span)?;
                    }
                    let vty = Type::Vec(Box::new(elem_ty));
                    self.register_generic_type(&vty);
                    vty
                }
            }
            ExprKind::Var(name) => {
                if name == "None" {
                    match expected {
                        Some(Type::Option(inner)) => {
                            let opt = Type::Option(inner.clone());
                            self.register_generic_type(&opt);
                            opt
                        }
                        _ => {
                            return Err(Diagnostic::error(
                                "cannot infer type of 'None'; add a type annotation like ': Option[i64]'",
                                expr.span,
                            ));
                        }
                    }
                } else if let Some(ename) = self.variant_to_enum.get(name).cloned() {
                    if let Some(einfo) = self.enums.get(&ename) {
                        let v = einfo.variants.iter().find(|v| &v.name == name).ok_or_else(|| {
                            Diagnostic::error(
                                format!("enum '{}' has no variant '{}'", ename, name),
                                expr.span,
                            )
                        })?;
                        if !v.fields.is_empty() {
                            return Err(Diagnostic::error(
                                format!(
                                    "variant '{}' requires {} argument(s)",
                                    name,
                                    v.fields.len()
                                ),
                                expr.span,
                            ));
                        }
                        Type::Enum(ename)
                    } else if let Some(edef) = self.generic_enums.get(&ename).cloned() {
                        if let Some(Type::Enum(concrete_ename)) = expected {
                            self.enum_variant_types
                                .insert((expr.span.start, expr.span.end), concrete_ename.clone());
                            Type::Enum(concrete_ename.clone())
                        } else {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot infer generic arguments for enum '{}::{}'; annotate the type",
                                    edef.name, name
                                ),
                                expr.span,
                            ));
                        }
                    } else {
                        return Err(Diagnostic::error(
                            format!("unknown enum '{}'", ename),
                            expr.span,
                        ));
                    }
                } else if self.lookup_var(name).is_none() {
                    if let Some(sig) = self.fns.get(name).cloned() {
                        if sig.is_unsafe || sig.is_extern {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot use unsafe/extern function '{}' as a safe fn value",
                                    name
                                ),
                                expr.span,
                            ));
                        }
                        let fty = Type::Fn {
                            params: sig.params.iter().map(|(_, t)| t.clone()).collect(),
                            ret: Box::new(sig.return_type.clone()),
                        };
                        self.register_generic_type(&fty);
                        self.fn_wrappers.insert(name.clone(), fty.clone());
                        self.fn_value_refs
                            .insert((expr.span.start, expr.span.end), name.clone());
                        fty
                    } else {
                        self.consume_var(name, expr.span)?
                    }
                } else {
                    self.consume_var(name, expr.span)?
                }
            }
            ExprKind::TypeApp { .. } => {
                return Err(Diagnostic::error(
                    "type application must be followed by '(...)' or '.method(...)'",
                    expr.span,
                ));
            }
            ExprKind::Unary { op, expr: inner } => {
                let inner_ty = self.check_expr(inner, expected)?;
                match op {
                    UnaryOp::Neg => {
                        if !inner_ty.is_numeric() {
                            return Err(Diagnostic::error(
                                format!("cannot negate type '{}'", inner_ty),
                                expr.span,
                            ));
                        }
                        inner_ty
                    }
                    UnaryOp::Not => {
                        self.expect_type(&Type::Bool, &inner_ty, inner.span)?;
                        Type::Bool
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                let (lty, rty) = if matches!(op, BinaryOp::Eq | BinaryOp::NotEq) {
                    let lty = self.check_expr_borrow_read(left)?;
                    let rty = if matches!(
                        right.kind,
                        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Closure { .. }
                    ) || matches!(&right.kind, ExprKind::Var(n) if n == "None")
                    {
                        self.check_expr(right, Some(&lty))?
                    } else {
                        self.check_expr_borrow_read(right)?
                    };
                    (lty, rty)
                } else {
                    let lty = self.check_expr(left, None)?;
                    let rty = self.check_expr(right, Some(&lty))?;
                    (lty, rty)
                };
                self.expect_type(&lty, &rty, right.span)?;
                match op {
                    BinaryOp::Add
                    | BinaryOp::Sub
                    | BinaryOp::Mul
                    | BinaryOp::Div
                    | BinaryOp::Rem => {
                        if !lty.is_numeric() {
                            return Err(Diagnostic::error(
                                format!("arithmetic operator requires numeric types, found '{}'", lty),
                                expr.span,
                            ));
                        }
                        if *op == BinaryOp::Rem && !lty.is_integer() {
                            return Err(Diagnostic::error(
                                "remainder '%' requires integer operands",
                                expr.span,
                            ));
                        }
                        lty
                    }
                    BinaryOp::Eq | BinaryOp::NotEq => {
                        let comparable = lty.is_numeric()
                            || matches!(
                                lty,
                                Type::Bool | Type::Str | Type::OwnedString | Type::RawPtr { .. }
                            );
                        if !comparable {
                            return Err(Diagnostic::error(
                                format!("cannot compare values of type '{}' with '==' or '!='", lty),
                                expr.span,
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq => {
                        if !lty.is_numeric() {
                            return Err(Diagnostic::error(
                                format!(
                                    "comparison operator requires numeric types, found '{}'",
                                    lty
                                ),
                                expr.span,
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        self.expect_type(&Type::Bool, &lty, left.span)?;
                        Type::Bool
                    }
                }
            }
            ExprKind::Borrow { is_mut, expr: inner } => {
                if let Some(Type::Slice(elem)) = expected {
                    if !*is_mut {
                        let inner_ty = self.check_expr_borrow_read(inner)?;
                        if let Type::Vec(velem) = inner_ty {
                            if &velem == elem {
                                let sl = Type::Slice(elem.clone());
                                self.register_generic_type(&sl);
                                self.record_expr_type(expr.span, sl.clone());
                                return Ok(sl);
                            }
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot borrow 'Vec[{}]' as slice '&[{}]'",
                                    velem, elem
                                ),
                                expr.span,
                            ));
                        }
                        return Err(Diagnostic::error(
                            format!("cannot borrow '{}' as slice '&[{}]'", inner_ty, elem),
                            expr.span,
                        ));
                    }
                }
                let inner_ty = match &inner.kind {
                    ExprKind::Var(name) => self.check_temp_borrow(name, *is_mut, expr.span, inner.span)?,
                    ExprKind::SelfVal => self.check_temp_borrow("self", *is_mut, expr.span, inner.span)?,
                    ExprKind::Field { .. } | ExprKind::Deref(_) => {
                        let ty = self.check_expr_borrow_read(inner)?;
                        if *is_mut {
                            self.ensure_mut_receiver(inner, &ty.to_string(), expr.span)?;
                        }
                        ty
                    }
                    _ => self.check_expr(inner, None)?,
                };
                Type::Ref {
                    is_mut: *is_mut,
                    inner: Box::new(inner_ty),
                }
            }
            ExprKind::Deref(inner) => {
                let inner_ty = self.check_expr_borrow_read(inner)?;
                match inner_ty {
                    Type::Ref { inner: pointee, .. } => {
                        if !pointee.is_copy() {
                            return Err(Diagnostic::error(
                                format!("cannot move non-Copy type '{}' out of a reference", pointee),
                                expr.span,
                            ));
                        }
                        *pointee
                    }
                    Type::Box(pointee) => {
                        if !pointee.is_copy() {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot move non-Copy type '{}' out of Box via '*'; use '.into_inner()'",
                                    pointee
                                ),
                                expr.span,
                            ));
                        }
                        *pointee
                    }
                    Type::RawPtr { inner: pointee, .. } => {
                        if self.unsafe_depth == 0 {
                            return Err(Diagnostic::error(
                                "dereference of raw pointer requires an 'unsafe:' block",
                                expr.span,
                            ));
                        }
                        if !pointee.is_copy() {
                            return Err(Diagnostic::error(
                                format!("cannot copy non-Copy type '{}' via raw pointer", pointee),
                                expr.span,
                            ));
                        }
                        *pointee
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot dereference non-pointer type '{}'", other),
                            expr.span,
                        ));
                    }
                }
            }
            ExprKind::Try(inner) => {
                let inner_ty = self.check_expr(inner, None)?;
                self.register_generic_type(&inner_ty);
                match inner_ty {
                    Type::Result(ok, err) => match &self.current_return {
                        Type::Result(_, ret_err) => {
                            if &err != ret_err {
                                return Err(Diagnostic::error(
                                    format!(
                                        "incompatible error type in '?': function returns '{}', expression has '{}'",
                                        ret_err, err
                                    ),
                                    expr.span,
                                ));
                            }
                            (*ok).clone()
                        }
                        other => {
                            return Err(Diagnostic::error(
                                format!(
                                    "the '?' operator on Result can only be used in a function returning Result, found '{}'",
                                    other
                                ),
                                expr.span,
                            ));
                        }
                    },
                    Type::Option(val_ty) => match &self.current_return {
                        Type::Option(_) => (*val_ty).clone(),
                        other => {
                            return Err(Diagnostic::error(
                                format!(
                                    "the '?' operator on Option can only be used in a function returning Option, found '{}'",
                                    other
                                ),
                                expr.span,
                            ));
                        }
                    },
                    other => {
                        return Err(Diagnostic::error(
                            format!(
                                "the '?' operator requires 'Result[T, E]' or 'Option[T]', found '{}'",
                                other
                            ),
                            expr.span,
                        ));
                    }
                }
            }
            ExprKind::Index { target, index } => {
                let target_ty = self.check_expr_borrow_read(target)?;
                let idx_ty = self.check_expr(index, Some(&Type::I64))?;
                if !idx_ty.is_integer() {
                    return Err(Diagnostic::error(
                        format!("index must be an integer, found '{}'", idx_ty),
                        index.span,
                    ));
                }
                match peel_ref(&target_ty) {
                    Type::Vec(elem) | Type::Slice(elem) => {
                        if !elem.is_copy() {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot index-move non-Copy element type '{}'; use '.get(...)' or borrow",
                                    elem
                                ),
                                expr.span,
                            ));
                        }
                        (**elem).clone()
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot index into type '{}'", other),
                            expr.span,
                        ));
                    }
                }
            }
            ExprKind::Cast { expr: inner, ty } => {
                let from_ty = self.check_expr(inner, None)?;
                let to_ty = self.resolve_type(ty)?;
                let valid = ((from_ty.is_numeric() || from_ty == Type::Bool) && to_ty.is_numeric())
                    || (matches!(from_ty, Type::Ref { .. }) && matches!(to_ty, Type::RawPtr { .. }))
                    || (matches!(from_ty, Type::RawPtr { .. })
                        && matches!(to_ty, Type::RawPtr { .. } | Type::Usize | Type::U64 | Type::Isize))
                    || (from_ty.is_integer() && matches!(to_ty, Type::RawPtr { .. }));
                if !valid {
                    return Err(Diagnostic::error(
                        format!("cannot cast '{}' as '{}'", from_ty, to_ty),
                        expr.span,
                    ));
                }
                to_ty
            }
            ExprKind::Closure { params, ret, body } => {
                self.check_closure(params, ret.as_ref(), body, expected, None, expr.span)?
            }
            ExprKind::StructInit {
                name,
                type_args,
                fields,
            } => {
                let sname = if self.generic_structs.contains_key(name) {
                    let def = self.generic_structs.get(name).unwrap().clone();
                    if !type_args.is_empty() {
                        let mut concrete = Vec::new();
                        for ta in type_args {
                            concrete.push(self.resolve_type(ta)?);
                        }
                        let ty = self.instantiate_generic_struct(&def, &concrete, expr.span)?;
                        match ty {
                            Type::Struct(s) => s,
                            _ => unreachable!(),
                        }
                    } else if let Some(Type::Struct(expected_name)) = expected {
                        if expected_name.starts_with(&format!("{}__", name)) {
                            expected_name.clone()
                        } else {
                            let mut inferred_map: BTreeMap<String, Type> = BTreeMap::new();
                            for (fname, fexpr) in fields {
                                if let Some(fdef) = def.fields.iter().find(|f| &f.name == fname) {
                                    let actual_ty = self.check_expr_borrow_read(fexpr)?;
                                    unify_type_expr(&fdef.ty, &actual_ty, &mut inferred_map);
                                }
                            }
                            let mut concrete = Vec::new();
                            for gp in &def.generics {
                                let ct = inferred_map.get(&gp.name).cloned().ok_or_else(|| {
                                    Diagnostic::error(
                                        format!(
                                            "cannot infer generic parameter '{}' for '{}'; specify {}[...]",
                                            gp.name, name, name
                                        ),
                                        expr.span,
                                    )
                                })?;
                                concrete.push(ct);
                            }
                            let ty = self.instantiate_generic_struct(&def, &concrete, expr.span)?;
                            match ty {
                                Type::Struct(s) => s,
                                _ => unreachable!(),
                            }
                        }
                    } else {
                        // Infer generic args from field expressions!
                        let mut inferred_map: BTreeMap<String, Type> = BTreeMap::new();
                        for (fname, fexpr) in fields {
                            if let Some(fdef) = def.fields.iter().find(|f| &f.name == fname) {
                                let actual_ty = self.check_expr_borrow_read(fexpr)?;
                                unify_type_expr(&fdef.ty, &actual_ty, &mut inferred_map);
                            }
                        }
                        let mut concrete = Vec::new();
                        for gp in &def.generics {
                            let ct = inferred_map.get(&gp.name).cloned().ok_or_else(|| {
                                Diagnostic::error(
                                    format!(
                                        "cannot infer generic parameter '{}' for '{}'; specify {}[...]",
                                        gp.name, name, name
                                    ),
                                    expr.span,
                                )
                            })?;
                            concrete.push(ct);
                        }
                        let ty = self.instantiate_generic_struct(&def, &concrete, expr.span)?;
                        match ty {
                            Type::Struct(s) => s,
                            _ => unreachable!(),
                        }
                    }
                } else {
                    name.clone()
                };

                self.struct_init_names
                    .insert((expr.span.start, expr.span.end), sname.clone());

                let sinfo = self.structs.get(&sname).cloned().ok_or_else(|| {
                    Diagnostic::error(format!("unknown struct '{}'", sname), expr.span)
                })?;
                if fields.len() != sinfo.fields.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "struct '{}' expects {} field(s), got {}",
                            sname,
                            sinfo.fields.len(),
                            fields.len()
                        ),
                        expr.span,
                    ));
                }
                let mut seen = BTreeSet::new();
                for (fname, fexpr) in fields {
                    if !seen.insert(fname.clone()) {
                        return Err(Diagnostic::error(
                            format!("duplicate field '{}' in struct '{}'", fname, sname),
                            fexpr.span,
                        ));
                    }
                    let expected_fty = sinfo
                        .fields
                        .iter()
                        .find(|(n, _)| n == fname)
                        .map(|(_, t)| t.clone())
                        .ok_or_else(|| {
                            Diagnostic::error(
                                format!("struct '{}' has no field '{}'", sname, fname),
                                fexpr.span,
                            )
                        })?;
                    let actual_fty = self.check_expr(fexpr, Some(&expected_fty))?;
                    self.expect_or_coerce(&expected_fty, &actual_fty, fexpr.span)?;
                }
                Type::Struct(sname)
            }
            ExprKind::Field { object, field } => {
                return self.check_field_access(object, field, expr.span, false);
            }
            ExprKind::Call { callee, args } => self.check_call(callee, args, expected, expr.span)?,
            ExprKind::MethodCall {
                receiver,
                method,
                args,
            } => self.check_method_call(receiver, method, args, expected, expr.span)?,
        };

        self.register_generic_type(&ty);
        self.record_expr_type(expr.span, ty.clone());
        Ok(ty)
    }

    fn check_temp_borrow(
        &mut self,
        name: &str,
        is_mut: bool,
        borrow_span: Span,
        inner_span: Span,
    ) -> Result<Type, Diagnostic> {
        self.ensure_usable(name, borrow_span)?;
        let info = self.lookup_var(name).cloned().ok_or_else(|| {
            Diagnostic::error(format!("cannot find variable '{}'", name), borrow_span)
        })?;
        if is_mut {
            if !info.is_mut {
                return Err(Diagnostic::error(
                    format!("cannot borrow immutable variable '{}' as mutable", name),
                    borrow_span,
                ));
            }
            if info.mut_borrowed || info.shared_borrows > 0 {
                return Err(Diagnostic::error(
                    format!(
                        "cannot borrow '{}' as mutable because it is already borrowed",
                        name
                    ),
                    borrow_span,
                ));
            }
        } else if info.mut_borrowed {
            return Err(Diagnostic::error(
                format!(
                    "cannot borrow '{}' as immutable because it is mutably borrowed",
                    name
                ),
                borrow_span,
            ));
        }
        self.record_expr_type(inner_span, info.ty.clone());
        Ok(info.ty)
    }

    fn check_call(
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
                let variant_def = edef.variants.iter().find(|v| v.name == name).unwrap().clone();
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
                    format!("call to unsafe function '{}' requires an 'unsafe:' block", name),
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
                    if sig.is_extern { "extern function" } else { "unsafe function" },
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

    fn check_method_call(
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
                    return Err(Diagnostic::error("Vec[T].new() expects 0 arguments and 1 type arg", span));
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
            ExprKind::TypeApp { name, type_args } if name == "Box" && method == "new" => {
                if args.len() != 1 || type_args.len() != 1 {
                    return Err(Diagnostic::error("Box[T].new(val) expects 1 argument and 1 type arg", span));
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
                let variant_def = edef.variants.iter().find(|v| v.name == method).unwrap().clone();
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
                            for ((ft, at), arg) in fields.iter().zip(arg_types.iter()).zip(args.iter()) {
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
            (Type::Str | Type::OwnedString | Type::Vec(_) | Type::Slice(_) | Type::HashMap(_, _), "len") => {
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
                    return Err(Diagnostic::error(".insert(key, val) takes 2 arguments", span));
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
                    return Err(Diagnostic::error(".contains_key(key) takes 1 argument", span));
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
                let fn_ty = self.check_fn_arg_with_params(&args[0], &[(*elem).as_ref().clone()], None)?;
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
                self.check_fn_arg_with_params(&args[0], &[(*elem).as_ref().clone()], Some(&Type::Bool))?;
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
                self.check_fn_arg_with_params(&args[0], &[(*elem).as_ref().clone()], Some(&Type::Bool))?;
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
                self.check_fn_arg_with_params(&args[0], &[(*elem).as_ref().clone()], Some(&Type::Unit))?;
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
            _ => {}
        }

        // 4. User-defined `impl` / `trait` methods!
        self.check_user_method_call(receiver, &base_ty, method, args, span)
    }

    fn check_assoc_fn_call(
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
                    format!("call to unsafe function '{}.{}' requires 'unsafe:'", type_name, method),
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
            let sig = self.check_fn(&tpl.fn_def, Some(self_ty), template_subst.clone(), c_name.clone())?;
            for (arg, (_, pty)) in args.iter().zip(sig.params.iter()) {
                let aty = self.check_expr(arg, Some(pty))?;
                self.expect_or_coerce(pty, &aty, arg.span)?;
            }
            self.call_targets
                .insert((span.start, span.end), CallTarget::AssocFn { c_name });
            return Ok(sig.return_type);
        }

        Err(Diagnostic::error(
            format!("type '{}' has no associated function '{}'", type_name, method),
            span,
        ))
    }

    fn check_user_method_call(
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
                format!("call to unsafe method '{}' requires an 'unsafe:' block", method),
                span,
            ));
        }

        match recv_kind {
            ReceiverKind::Ref { is_mut: true } => {
                self.ensure_mut_receiver(receiver, &type_key, span)?;
            }
            ReceiverKind::Value { .. } => {
                match &receiver.kind {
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
                }
            }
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

    fn check_field_access(
        &mut self,
        object: &Expr,
        field: &str,
        expr_span: Span,
        allow_non_copy: bool,
    ) -> Result<Type, Diagnostic> {
        if let ExprKind::Var(ename) = &object.kind {
            if let Some(einfo) = self.enums.get(ename) {
                let v = einfo
                    .variants
                    .iter()
                    .find(|v| &v.name == field)
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!("enum '{}' has no variant '{}'", ename, field),
                            expr_span,
                        )
                    })?;
                if !v.fields.is_empty() {
                    return Err(Diagnostic::error(
                        format!(
                            "variant '{}.{}' requires {} argument(s)",
                            ename,
                            field,
                            v.fields.len()
                        ),
                        expr_span,
                    ));
                }
                let ty = Type::Enum(ename.clone());
                self.register_generic_type(&ty);
                self.record_expr_type(expr_span, ty.clone());
                self.enum_variant_types
                    .insert((expr_span.start, expr_span.end), ename.clone());
                return Ok(ty);
            }
        }
        if let ExprKind::TypeApp { name: ename, type_args } = &object.kind {
            if let Some(def) = self.generic_enums.get(ename).cloned() {
                let vdef = def
                    .variants
                    .iter()
                    .find(|v| v.name == field)
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!("enum '{}' has no variant '{}'", ename, field),
                            expr_span,
                        )
                    })?;
                if !vdef.fields.is_empty() {
                    return Err(Diagnostic::error(
                        format!(
                            "variant '{}.{}' requires {} argument(s)",
                            ename,
                            field,
                            vdef.fields.len()
                        ),
                        expr_span,
                    ));
                }
                let mut concrete = Vec::new();
                for ta in type_args {
                    concrete.push(self.resolve_type(ta)?);
                }
                let ety = self.instantiate_generic_enum(&def, &concrete, expr_span)?;
                if let Type::Enum(mangled) = &ety {
                    self.enum_variant_types
                        .insert((expr_span.start, expr_span.end), mangled.clone());
                }
                self.record_expr_type(expr_span, ety.clone());
                return Ok(ety);
            }
        }

        let obj_ty = self.check_expr_borrow_read(object)?;
        let base_ty = peel_ref_or_box(&obj_ty);
        let fty = match base_ty {
            Type::Struct(sname) => {
                let sinfo = self.structs.get(sname).unwrap();
                let fty = sinfo
                    .fields
                    .iter()
                    .find(|(n, _)| n == field)
                    .map(|(_, t)| t.clone())
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!("struct '{}' has no field '{}'", sname, field),
                            expr_span,
                        )
                    })?;
                if !allow_non_copy && !fty.is_copy() {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot move non-Copy field '{}' out of struct '{}'",
                            field, sname
                        ),
                        expr_span,
                    ));
                }
                fty
            }
            other => {
                return Err(Diagnostic::error(
                    format!("cannot access field '{}' on '{}'", field, other),
                    expr_span,
                ));
            }
        };
        self.register_generic_type(&fty);
        self.record_expr_type(expr_span, fty.clone());
        Ok(fty)
    }

    fn ensure_mut_receiver(
        &self,
        receiver: &Expr,
        type_label: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let mut cur = receiver;
        loop {
            match &cur.kind {
                ExprKind::Var(name) => return self.ensure_mut_var(name, type_label, span),
                ExprKind::SelfVal => return self.ensure_mut_var("self", type_label, span),
                ExprKind::Field { object, .. } => {
                    if let Some(obj_ty) = self.expr_types.get(&(object.span.start, object.span.end)) {
                        match obj_ty {
                            Type::Ref { is_mut: false, .. } => {
                                return Err(Diagnostic::error(
                                    format!(
                                        "cannot mutate '{}' through immutable reference '{}'",
                                        type_label, obj_ty
                                    ),
                                    span,
                                ));
                            }
                            Type::RawPtr { is_mut: false, .. } => {
                                return Err(Diagnostic::error(
                                    format!(
                                        "cannot mutate '{}' through const raw pointer '{}'",
                                        type_label, obj_ty
                                    ),
                                    span,
                                ));
                            }
                            _ => {}
                        }
                    }
                    cur = object.as_ref();
                }
                ExprKind::Deref(inner) => {
                    if let Some(inner_ty) = self.expr_types.get(&(inner.span.start, inner.span.end)) {
                        match inner_ty {
                            Type::Ref { is_mut: false, .. } => {
                                return Err(Diagnostic::error(
                                    format!(
                                        "cannot mutate '{}' through immutable reference '{}'",
                                        type_label, inner_ty
                                    ),
                                    span,
                                ));
                            }
                            Type::RawPtr { is_mut: false, .. } => {
                                return Err(Diagnostic::error(
                                    format!(
                                        "cannot mutate '{}' through const raw pointer '{}'",
                                        type_label, inner_ty
                                    ),
                                    span,
                                ));
                            }
                            Type::RawPtr { is_mut: true, .. } => {
                                if self.unsafe_depth == 0 {
                                    return Err(Diagnostic::error(
                                        "dereference of raw pointer requires an 'unsafe:' block",
                                        span,
                                    ));
                                }
                                return Ok(());
                            }
                            _ => {}
                        }
                    }
                    cur = inner.as_ref();
                }
                _ => {
                    return Err(Diagnostic::error(
                        format!(
                            "cannot mutate temporary or unsupported '{}' receiver expression",
                            type_label
                        ),
                        span,
                    ));
                }
            }
        }
    }

    fn ensure_mut_var(
        &self,
        name: &str,
        type_label: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        self.ensure_usable(name, span)?;
        let info = self.lookup_var(name).ok_or_else(|| {
            Diagnostic::error(format!("cannot find variable '{}' in scope", name), span)
        })?;
        if info.shared_borrows > 0 || info.mut_borrowed {
            return Err(Diagnostic::error(
                format!("cannot mutate '{}' while it is borrowed", name),
                span,
            ));
        }
        match &info.ty {
            Type::Ref { is_mut: true, .. } => Ok(()),
            Type::Ref { is_mut: false, .. } => Err(Diagnostic::error(
                format!("cannot call mutable method on immutable '&{}'", type_label),
                span,
            )),
            Type::Slice(_) => Err(Diagnostic::error(
                "cannot mutate elements of immutable slice '&[T]'",
                span,
            )),
            _ => {
                if !info.is_mut {
                    return Err(Diagnostic::error(
                        format!("cannot mutate immutable {} '{}'", type_label, name),
                        span,
                    ));
                }
                Ok(())
            }
        }
    }

    fn ensure_usable(&self, name: &str, span: Span) -> Result<(), Diagnostic> {
        let info = self.lookup_var(name).ok_or_else(|| {
            Diagnostic::error(format!("cannot find variable '{}' in scope", name), span)
        })?;
        match info.state {
            OwnershipState::Owned => Ok(()),
            OwnershipState::Moved(move_span) => Err(Diagnostic::error(
                format!(
                    "use of moved value '{}' (moved at line {})",
                    name, move_span.line
                ),
                span,
            )
            .with_hint(format!(
                "borrow with '&{}' or duplicate with '{}.clone()'",
                name, name
            ))),
            OwnershipState::MaybeMoved(move_span) => Err(Diagnostic::error(
                format!(
                    "use of possibly moved value '{}' (moved in branch at line {})",
                    name, move_span.line
                ),
                span,
            )),
        }
    }

    fn consume_var(&mut self, name: &str, span: Span) -> Result<Type, Diagnostic> {
        self.ensure_usable(name, span)?;
        let (info, depth) = {
            let (i, d) = self.lookup_var_with_depth(name).unwrap();
            (i.clone(), d)
        };
        if !info.ty.is_copy() {
            if info.is_borrowed_binding {
                return Err(Diagnostic::error(
                    format!(
                        "cannot move non-Copy pattern binding '{}' out of borrowed match",
                        name
                    ),
                    span,
                )
                .with_hint(format!(
                    "borrow with '&{}' or duplicate with '{}.clone()'",
                    name, name
                )));
            }
            if info.shared_borrows > 0 || info.mut_borrowed {
                return Err(Diagnostic::error(
                    format!("cannot move out of '{}' because it is borrowed", name),
                    span,
                ));
            }
            if let Some(v) = self.lookup_var_mut(name) {
                v.state = OwnershipState::Moved(span);
            }
        } else if info.mut_borrowed {
            return Err(Diagnostic::error(
                format!("cannot read '{}' while it is mutably borrowed", name),
                span,
            ));
        }
        self.record_capture_if_outer(name, &info.ty, depth, span)?;
        Ok(info.ty)
    }

    fn is_dyn_ref_type(ty: &Type) -> bool {
        matches!(ty, Type::Ref { inner, .. } if matches!(inner.as_ref(), Type::DynTrait(_)))
    }

    fn type_expr_uses_self(te: &TypeExpr) -> bool {
        match &te.kind {
            TypeExprKind::Named(n, args) => n == "Self" || args.iter().any(Self::type_expr_uses_self),
            TypeExprKind::Ref { inner, .. }
            | TypeExprKind::Ptr { inner, .. }
            | TypeExprKind::Slice(inner) => Self::type_expr_uses_self(inner),
            TypeExprKind::Fn { params, ret } => {
                params.iter().any(Self::type_expr_uses_self) || Self::type_expr_uses_self(ret)
            }
            TypeExprKind::DynTrait(_) | TypeExprKind::Unit => false,
        }
    }

    fn ensure_dyn_trait_resolved(&mut self, trait_name: &str, span: Span) -> Result<(), Diagnostic> {
        if self.dyn_traits.contains_key(trait_name) {
            return Ok(());
        }
        let trait_def = self
            .traits
            .get(trait_name)
            .cloned()
            .ok_or_else(|| Diagnostic::error(format!("unknown trait '{}'", trait_name), span))?;

        let saved_self = self.current_self_ty.take();
        let saved_subst = std::mem::take(&mut self.current_type_subst);
        let mut methods = Vec::new();
        for m in &trait_def.methods {
            let receiver_mut = match m.receiver {
                Some(ReceiverKind::Ref { is_mut }) => is_mut,
                _ => {
                    self.current_self_ty = saved_self;
                    self.current_type_subst = saved_subst;
                    return Err(Diagnostic::error(
                        format!(
                            "trait '{}' cannot be used as 'dyn {}': method '{}' must take '&self' or '&mut self'",
                            trait_name, trait_name, m.name
                        ),
                        m.span,
                    ));
                }
            };
            if m.params.iter().any(|p| Self::type_expr_uses_self(&p.ty))
                || m.return_type
                    .as_ref()
                    .map(Self::type_expr_uses_self)
                    .unwrap_or(false)
            {
                self.current_self_ty = saved_self;
                self.current_type_subst = saved_subst;
                return Err(Diagnostic::error(
                    format!(
                        "trait '{}' cannot be used as 'dyn {}': method '{}' references 'Self'",
                        trait_name, trait_name, m.name
                    ),
                    m.span,
                ));
            }
            let mut params = Vec::new();
            for p in &m.params {
                params.push(self.resolve_type(&p.ty)?);
            }
            let return_type = match &m.return_type {
                Some(rt) => self.resolve_type(rt)?,
                None => Type::Unit,
            };
            methods.push(DynTraitMethod {
                name: m.name.clone(),
                receiver_mut,
                params,
                return_type,
            });
        }
        self.current_self_ty = saved_self;
        self.current_type_subst = saved_subst;
        self.dyn_traits.insert(trait_name.to_string(), methods);
        Ok(())
    }

    fn ensure_trait_methods_compiled(
        &mut self,
        trait_name: &str,
        concrete: &Type,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let type_key = base_type_name(concrete);
        let raw_name = type_key.split("__").next().unwrap_or(&type_key).to_string();
        let method_names: Vec<String> = self
            .traits
            .get(trait_name)
            .map(|td| td.methods.iter().map(|m| m.name.clone()).collect())
            .unwrap_or_default();
        for mname in method_names {
            let c_name = method_c_name(&type_key, &mname);
            if self.mono_fn_set.contains(&c_name) {
                continue;
            }
            let tpl = self
                .method_templates
                .iter()
                .find(|t| {
                    (t.target_name == type_key || t.target_name == raw_name)
                        && t.fn_def.name == mname
                        && t.fn_def.receiver.is_some()
                })
                .cloned()
                .ok_or_else(|| {
                    Diagnostic::error(
                        format!(
                            "type '{}' is missing method '{}' for trait '{}'",
                            concrete, mname, trait_name
                        ),
                        span,
                    )
                })?;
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
            self.check_fn(&tpl.fn_def, Some(concrete.clone()), subst, c_name)?;
        }
        Ok(())
    }

    fn check_dyn_method_call(
        &mut self,
        recv_ty: &Type,
        trait_name: &str,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        self.ensure_dyn_trait_resolved(trait_name, span)?;
        let recv_is_mut = matches!(recv_ty, Type::Ref { is_mut: true, .. });
        let dyn_method = self
            .dyn_traits
            .get(trait_name)
            .and_then(|ms| ms.iter().find(|m| m.name == method))
            .cloned()
            .ok_or_else(|| {
                Diagnostic::error(
                    format!("trait '{}' has no method '{}'", trait_name, method),
                    span,
                )
            })?;

        if dyn_method.receiver_mut && !recv_is_mut {
            return Err(Diagnostic::error(
                format!(
                    "cannot call '&mut self' method '{}' on immutable '&dyn {}'",
                    method, trait_name
                ),
                span,
            ));
        }
        if args.len() != dyn_method.params.len() {
            return Err(Diagnostic::error(
                format!(
                    "method '{}' on 'dyn {}' expects {} argument(s), got {}",
                    method,
                    trait_name,
                    dyn_method.params.len(),
                    args.len()
                ),
                span,
            ));
        }
        for (arg, pty) in args.iter().zip(dyn_method.params.iter()) {
            let aty = self.check_expr(arg, Some(pty))?;
            self.expect_or_coerce(pty, &aty, arg.span)?;
        }
        self.call_targets.insert(
            (span.start, span.end),
            CallTarget::DynMethod {
                trait_name: trait_name.to_string(),
                method: method.to_string(),
            },
        );
        Ok(dyn_method.return_type)
    }

    fn expect_or_coerce(
        &mut self,
        expected: &Type,
        actual: &Type,
        span: Span,
    ) -> Result<(), Diagnostic> {
        if expected == actual || *actual == Type::Never {
            return Ok(());
        }
        if let Type::Ref {
            is_mut: exp_mut,
            inner: exp_inner,
        } = expected
        {
            if let Type::DynTrait(trait_name) = exp_inner.as_ref() {
                if let Type::Ref {
                    is_mut: act_mut,
                    inner: act_inner,
                } = actual
                {
                    if *exp_mut && !*act_mut {
                        return Err(Diagnostic::error(
                            format!(
                                "cannot coerce immutable reference '{}' to '&mut dyn {}'",
                                actual, trait_name
                            ),
                            span,
                        ));
                    }
                    if let Type::DynTrait(act_trait) = act_inner.as_ref() {
                        if act_trait == trait_name {
                            return Ok(());
                        }
                    } else {
                        let concrete = act_inner.as_ref();
                        let type_key = base_type_name(concrete);
                        let raw_name = type_key.split("__").next().unwrap_or(&type_key).to_string();
                        if !self.trait_impls.contains(&(trait_name.clone(), type_key.clone()))
                            && !self.trait_impls.contains(&(trait_name.clone(), raw_name))
                        {
                            return Err(Diagnostic::error(
                                format!(
                                    "type '{}' does not implement trait '{}'",
                                    concrete, trait_name
                                ),
                                span,
                            ));
                        }
                        self.ensure_dyn_trait_resolved(trait_name, span)?;
                        self.ensure_trait_methods_compiled(trait_name, concrete, span)?;
                        self.dyn_vtable_impls
                            .insert((trait_name.clone(), type_key.clone()), concrete.clone());
                        self.dyn_coercions
                            .insert((span.start, span.end), (trait_name.clone(), type_key));
                        return Ok(());
                    }
                }
            }
        }
        self.expect_type(expected, actual, span)
    }

    fn expect_type(&self, expected: &Type, actual: &Type, span: Span) -> Result<(), Diagnostic> {
        if expected == actual || *actual == Type::Never {
            return Ok(());
        }
        Err(Diagnostic::error(
            format!("type mismatch: expected '{}', found '{}'", expected, actual),
            span,
        ))
    }

    fn record_expr_type(&mut self, span: Span, ty: Type) {
        self.expr_types.insert((span.start, span.end), ty);
    }

    fn snapshot_states(&self) -> Vec<HashMap<String, OwnershipState>> {
        self.scopes
            .iter()
            .map(|s| s.iter().map(|(k, v)| (k.clone(), v.state.clone())).collect())
            .collect()
    }

    fn restore_states(&mut self, snapshot: &[HashMap<String, OwnershipState>]) {
        for (scope, snap) in self.scopes.iter_mut().zip(snapshot.iter()) {
            for (k, st) in snap {
                if let Some(var) = scope.get_mut(k) {
                    var.state = st.clone();
                }
            }
        }
    }

    fn merge_states(&self, merged: &mut [HashMap<String, OwnershipState>]) {
        for (scope, mscope) in self.scopes.iter().zip(merged.iter_mut()) {
            for (k, v) in scope {
                if let Some(mstate) = mscope.get_mut(k) {
                    match (&*mstate, &v.state) {
                        (OwnershipState::Owned, OwnershipState::Moved(sp))
                        | (OwnershipState::Owned, OwnershipState::MaybeMoved(sp)) => {
                            *mstate = OwnershipState::MaybeMoved(*sp);
                        }
                        (OwnershipState::Moved(sp), OwnershipState::Owned) => {
                            *mstate = OwnershipState::MaybeMoved(*sp);
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn check_format_print_args(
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

    fn check_str_like_arg(&mut self, arg: &Expr) -> Result<(), Diagnostic> {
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

    fn check_hashmap_lookup_key(&mut self, key_ty: &Type, arg: &Expr) -> Result<(), Diagnostic> {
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

    fn check_std_call(
        &mut self,
        mod_name: &str,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        if !matches!(mod_name, "fs" | "io" | "env") {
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
                    return Err(Diagnostic::error("std.env.args() expects 0 arguments", span));
                }
                Type::Vec(Box::new(Type::OwnedString))
            }
            ("env", "var") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error("std.env.var(name) expects 1 argument", span));
                }
                self.check_str_like_arg(&args[0])?;
                Type::Option(Box::new(Type::OwnedString))
            }
            _ => {
                return Err(Diagnostic::error(
                    format!("standard module 'std.{}' has no function '{}'", mod_name, method),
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

    fn record_capture_if_outer(
        &mut self,
        name: &str,
        ty: &Type,
        var_depth: usize,
        span: Span,
    ) -> Result<(), Diagnostic> {
        for (boundary, caps) in self.closure_captures.iter_mut() {
            if var_depth < *boundary {
                if !ty.is_copy() {
                    return Err(Diagnostic::error(
                        format!(
                            "closure cannot capture non-Copy variable '{}' by value",
                            name
                        ),
                        span,
                    )
                    .with_hint("only Copy values (numbers, bool, str, &T) can be captured in closures"));
                }
                caps.insert(name.to_string(), ty.clone());
            }
        }
        Ok(())
    }

    fn expr_has_captures(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Closure { .. } => {
                if let Some(cname) = self.closure_ids.get(&(expr.span.start, expr.span.end)) {
                    self.closures
                        .iter()
                        .find(|c| &c.c_name == cname)
                        .map_or(false, |c| !c.captures.is_empty())
                } else {
                    false
                }
            }
            ExprKind::Var(name) => self.lookup_var(name).map_or(false, |v| v.has_captures),
            ExprKind::StructInit { fields, .. } => {
                fields.iter().any(|(_, e)| self.expr_has_captures(e))
            }
            ExprKind::VecLit(elems) => elems.iter().any(|e| self.expr_has_captures(e)),
            ExprKind::Call { callee, args } => {
                self.expr_has_captures(callee) || args.iter().any(|a| self.expr_has_captures(a))
            }
            _ => false,
        }
    }

    fn check_fn_arg_with_params(
        &mut self,
        arg: &Expr,
        param_types: &[Type],
        expected_ret: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        if let ExprKind::Closure { params, ret, body } = &arg.kind {
            let fty = self.check_closure(
                params,
                ret.as_ref(),
                body,
                None,
                Some((param_types, expected_ret)),
                arg.span,
            )?;
            self.register_generic_type(&fty);
            self.record_expr_type(arg.span, fty.clone());
            return Ok(fty);
        }
        let expected_fn = expected_ret.map(|r| Type::Fn {
            params: param_types.to_vec(),
            ret: Box::new(r.clone()),
        });
        let actual = self.check_expr(arg, expected_fn.as_ref())?;
        match &actual {
            Type::Fn { params, ret } => {
                if params.len() != param_types.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "expected function taking {} parameter(s), found {}",
                            param_types.len(),
                            params.len()
                        ),
                        arg.span,
                    ));
                }
                for (ep, ap) in param_types.iter().zip(params.iter()) {
                    self.expect_type(ep, ap, arg.span)?;
                }
                if let Some(er) = expected_ret {
                    self.expect_type(er, ret, arg.span)?;
                }
                Ok(actual)
            }
            other => Err(Diagnostic::error(
                format!("expected a function or closure, found '{}'", other),
                arg.span,
            )),
        }
    }

    fn check_closure(
        &mut self,
        params: &[(String, Option<TypeExpr>)],
        ret_ann: Option<&TypeExpr>,
        body: &Expr,
        expected: Option<&Type>,
        param_hint: Option<(&[Type], Option<&Type>)>,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        let (hint_params, hint_ret): (Option<&[Type]>, Option<Type>) =
            if let Some((hp, hr)) = param_hint {
                (Some(hp), hr.cloned())
            } else if let Some(Type::Fn {
                params: ep,
                ret: er,
            }) = expected
            {
                (Some(ep.as_slice()), Some((**er).clone()))
            } else {
                (None, None)
            };

        if let Some(hp) = hint_params {
            if hp.len() != params.len() {
                return Err(Diagnostic::error(
                    format!(
                        "closure has {} parameter(s), expected {}",
                        params.len(),
                        hp.len()
                    ),
                    span,
                ));
            }
        }

        let mut resolved_params = Vec::new();
        for (i, (pname, pte)) in params.iter().enumerate() {
            let pty = match pte {
                Some(te) => self.resolve_type(te)?,
                None => hint_params
                    .and_then(|hp| hp.get(i).cloned())
                    .ok_or_else(|| {
                        Diagnostic::error(
                            format!(
                                "cannot infer type for closure parameter '{}'; annotate as '{}: Type'",
                                pname, pname
                            ),
                            span,
                        )
                    })?,
            };
            self.register_generic_type(&pty);
            resolved_params.push((pname.clone(), pty));
        }

        let expected_ret = match ret_ann {
            Some(te) => Some(self.resolve_type(te)?),
            None => hint_ret,
        };

        let boundary = self.scopes.len();
        self.closure_captures.push((boundary, BTreeMap::new()));
        self.push_scope();
        for (pname, pty) in &resolved_params {
            self.insert_var(
                pname.clone(),
                VarInfo {
                    ty: pty.clone(),
                    is_mut: false,
                    state: OwnershipState::Owned,
                    shared_borrows: 0,
                    mut_borrowed: false,
                    borrows_from: None,
                    has_captures: false,
                    is_borrowed_binding: false,
                },
            );
        }

        let saved_return = std::mem::replace(
            &mut self.current_return,
            expected_ret.clone().unwrap_or(Type::Unit),
        );
        let saved_expr_types = std::mem::take(&mut self.expr_types);
        let saved_let_types = std::mem::take(&mut self.let_types);
        let saved_call_targets = std::mem::take(&mut self.call_targets);
        let saved_struct_inits = std::mem::take(&mut self.struct_init_names);
        let saved_enum_variants = std::mem::take(&mut self.enum_variant_types);
        let saved_closure_ids = std::mem::take(&mut self.closure_ids);
        let saved_fn_value_refs = std::mem::take(&mut self.fn_value_refs);
        let saved_dyn_coercions = std::mem::take(&mut self.dyn_coercions);

        let body_res = self.check_expr(body, expected_ret.as_ref());
        self.current_return = saved_return;
        let body_ty = body_res?;
        let final_ret = if let Some(exp_r) = expected_ret {
            self.expect_or_coerce(&exp_r, &body_ty, body.span)?;
            exp_r
        } else {
            body_ty
        };

        let clos_info = FnTypeInfo {
            expr_types: std::mem::replace(&mut self.expr_types, saved_expr_types),
            let_types: std::mem::replace(&mut self.let_types, saved_let_types),
            call_targets: std::mem::replace(&mut self.call_targets, saved_call_targets),
            struct_init_names: std::mem::replace(&mut self.struct_init_names, saved_struct_inits),
            enum_variant_types: std::mem::replace(&mut self.enum_variant_types, saved_enum_variants),
            closure_ids: std::mem::replace(&mut self.closure_ids, saved_closure_ids),
            fn_value_refs: std::mem::replace(&mut self.fn_value_refs, saved_fn_value_refs),
            dyn_coercions: std::mem::replace(&mut self.dyn_coercions, saved_dyn_coercions),
        };

        self.pop_scope();
        let (_, caps_map) = self.closure_captures.pop().unwrap();

        let cname = format!("_kr_clos_{}", self.closures.len() + 1);
        let captures: Vec<(String, Type)> = caps_map.into_iter().collect();
        self.closures.push(ClosureDef {
            c_name: cname.clone(),
            params: resolved_params.clone(),
            return_type: final_ret.clone(),
            captures,
            body: body.clone(),
            info: clos_info,
        });
        self.closure_ids.insert((span.start, span.end), cname);

        let fn_ty = Type::Fn {
            params: resolved_params.into_iter().map(|(_, t)| t).collect(),
            ret: Box::new(final_ret),
        };
        self.register_generic_type(&fn_ty);
        Ok(fn_ty)
    }
}

fn peel_ref(ty: &Type) -> &Type {
    match ty {
        Type::Ref { inner, .. } => inner.as_ref(),
        other => other,
    }
}

fn peel_ref_or_box(ty: &Type) -> &Type {
    match ty {
        Type::Ref { inner, .. } | Type::Box(inner) => peel_ref_or_box(inner.as_ref()),
        other => other,
    }
}

fn base_type_name(ty: &Type) -> String {
    match ty {
        Type::Struct(n) | Type::Enum(n) => n.clone(),
        Type::OwnedString => "String".to_string(),
        _ => ty.mangle_c_ident(),
    }
}

fn method_c_name(type_key: &str, method: &str) -> String {
    format!("kr_m_{}_{}", sanitize_c_ident(type_key), method)
}

fn mangle_generic_name(base: &str, args: &[Type]) -> String {
    let parts: Vec<String> = args.iter().map(|t| t.mangle_c_ident()).collect();
    format!("{}__{}", base, parts.join("__"))
}

fn unify_type_expr(te: &TypeExpr, concrete: &Type, map: &mut BTreeMap<String, Type>) {
    match (&te.kind, concrete) {
        (TypeExprKind::Named(name, args), _) if args.is_empty() => {
            // If name is single uppercase or not a known primitive, treat as candidate type param
            if !matches!(
                name.as_str(),
                "bool"
                    | "i8"
                    | "i16"
                    | "i32"
                    | "i64"
                    | "isize"
                    | "u8"
                    | "u16"
                    | "u32"
                    | "u64"
                    | "usize"
                    | "f32"
                    | "f64"
                    | "str"
                    | "String"
            ) {
                map.entry(name.clone()).or_insert_with(|| concrete.clone());
            }
        }
        (TypeExprKind::Named(name, args), Type::Option(inner)) if name == "Option" && args.len() == 1 => {
            unify_type_expr(&args[0], inner, map);
        }
        (TypeExprKind::Named(name, args), Type::Vec(inner)) if name == "Vec" && args.len() == 1 => {
            unify_type_expr(&args[0], inner, map);
        }
        (TypeExprKind::Named(name, args), Type::Box(inner)) if name == "Box" && args.len() == 1 => {
            unify_type_expr(&args[0], inner, map);
        }
        (TypeExprKind::Named(name, args), Type::HashMap(k, v)) if name == "HashMap" && args.len() == 2 => {
            unify_type_expr(&args[0], k, map);
            unify_type_expr(&args[1], v, map);
        }
        (TypeExprKind::Named(name, args), Type::Result(ok, err)) if name == "Result" && args.len() == 2 => {
            unify_type_expr(&args[0], ok, map);
            unify_type_expr(&args[1], err, map);
        }
        (TypeExprKind::Ref { inner: te_in, .. }, Type::Ref { inner: c_in, .. }) => {
            unify_type_expr(te_in, c_in, map);
        }
        (TypeExprKind::Ptr { inner: te_in, .. }, Type::RawPtr { inner: c_in, .. }) => {
            unify_type_expr(te_in, c_in, map);
        }
        (TypeExprKind::Slice(te_in), Type::Slice(c_in)) => {
            unify_type_expr(te_in, c_in, map);
        }
        (
            TypeExprKind::Fn { params: tp, ret: tr },
            Type::Fn {
                params: cp,
                ret: cr,
            },
        ) if tp.len() == cp.len() => {
            for (t, c) in tp.iter().zip(cp.iter()) {
                unify_type_expr(t, c, map);
            }
            unify_type_expr(tr, cr, map);
        }
        _ => {}
    }
}

fn is_builtin_impl_type(name: &str) -> bool {
    builtin_impl_type(name).is_some()
}

fn builtin_impl_type(name: &str) -> Option<Type> {
    match name {
        "bool" => Some(Type::Bool),
        "i8" => Some(Type::I8),
        "i16" => Some(Type::I16),
        "i32" => Some(Type::I32),
        "i64" => Some(Type::I64),
        "isize" => Some(Type::Isize),
        "u8" => Some(Type::U8),
        "u16" => Some(Type::U16),
        "u32" => Some(Type::U32),
        "u64" => Some(Type::U64),
        "usize" => Some(Type::Usize),
        "f32" => Some(Type::F32),
        "f64" => Some(Type::F64),
        "str" => Some(Type::Str),
        "String" => Some(Type::OwnedString),
        _ => None,
    }
}

fn is_builtin_fn(name: &str) -> bool {
    matches!(
        name,
        "println" | "print" | "assert" | "Some" | "None" | "Ok" | "Err"
    )
}

fn is_hashable_key(ty: &Type) -> bool {
    ty.is_integer() || matches!(ty, Type::Bool | Type::Str | Type::OwnedString)
}

fn is_printable(ty: &Type) -> bool {
    let base = peel_ref(ty);
    matches!(
        base,
        Type::Bool
            | Type::I8
            | Type::I16
            | Type::I32
            | Type::I64
            | Type::Isize
            | Type::U8
            | Type::U16
            | Type::U32
            | Type::U64
            | Type::Usize
            | Type::F32
            | Type::F64
            | Type::Str
            | Type::OwnedString
    )
}
