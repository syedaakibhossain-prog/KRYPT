use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ast::*;
use crate::span::{Diagnostic, Span};
use crate::types::{sanitize_c_ident, EnumInfo, FnSig, StructInfo, Type};

mod borrow;
mod calls;
mod collect;
mod expr;
mod ml;
mod stmt;
mod types;

#[derive(Debug, Clone)]
pub enum CallTarget {
    Direct(String),
    FnValue,
    Method {
        c_name: String,
        receiver: ReceiverKind,
    },
    DynMethod {
        trait_name: String,
        method: String,
    },
    AssocFn {
        c_name: String,
    },
    EnumVariant {
        enum_name: String,
        variant_name: String,
    },
    Builtin(String),
}

#[derive(Debug, Clone)]
pub struct DynTraitMethod {
    pub name: String,
    pub receiver_mut: bool,
    pub params: Vec<Type>,
    pub return_type: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpawnCaptureKind {
    Copy,
    Move,
    SharedRef,
    MutRef,
}

#[derive(Debug, Clone)]
pub struct SpawnCapture {
    pub name: String,
    pub ty: Type,
    pub kind: SpawnCaptureKind,
}

#[derive(Debug, Clone)]
pub struct SpawnDef {
    pub c_name: String,
    pub expr: Expr,
    pub result_ty: Type,
    pub captures: Vec<SpawnCapture>,
    pub info: FnTypeInfo,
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
    pub spawn_ids: HashMap<(usize, usize), String>,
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
    pub join_handle_types: BTreeSet<Type>,
    pub channel_types: BTreeSet<Type>,
    pub mutex_types: BTreeSet<Type>,
    pub spawns: Vec<SpawnDef>,
    pub fn_types: BTreeSet<Type>,
    pub dyn_traits: BTreeMap<String, Vec<DynTraitMethod>>,
    pub dyn_vtable_impls: BTreeMap<(String, String), Type>,
    pub needs_math: bool,
    pub needs_threads: bool,
    pub uses_ml: bool,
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
        join_handle_types: BTreeSet::new(),
        channel_types: BTreeSet::new(),
        mutex_types: BTreeSet::new(),
        spawns: Vec::new(),
        fn_types: BTreeSet::new(),
        expr_types: HashMap::new(),
        let_types: HashMap::new(),
        call_targets: HashMap::new(),
        struct_init_names: HashMap::new(),
        enum_variant_types: HashMap::new(),
        closure_ids: HashMap::new(),
        fn_value_refs: HashMap::new(),
        dyn_coercions: HashMap::new(),
        spawn_ids: HashMap::new(),
        dyn_traits: BTreeMap::new(),
        dyn_vtable_impls: BTreeMap::new(),
        scopes: Vec::new(),
        closure_captures: Vec::new(),
        parallel_scopes: Vec::new(),
        parallel_borrows: Vec::new(),
        spawn_captures: Vec::new(),
        current_return: Type::Unit,
        current_self_ty: None,
        current_type_subst: BTreeMap::new(),
        loop_depth: 0,
        unsafe_depth: 0,
        needs_math: false,
        needs_threads: false,
        uses_ml: false,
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
        join_handle_types: checker.join_handle_types,
        channel_types: checker.channel_types,
        mutex_types: checker.mutex_types,
        spawns: checker.spawns,
        fn_types: checker.fn_types,
        dyn_traits: checker.dyn_traits,
        dyn_vtable_impls: checker.dyn_vtable_impls,
        needs_math: checker.needs_math,
        needs_threads: checker.needs_threads,
        uses_ml: checker.uses_ml,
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
    join_handle_types: BTreeSet<Type>,
    channel_types: BTreeSet<Type>,
    mutex_types: BTreeSet<Type>,
    spawns: Vec<SpawnDef>,
    fn_types: BTreeSet<Type>,
    expr_types: HashMap<(usize, usize), Type>,
    let_types: HashMap<(usize, usize), Type>,
    call_targets: HashMap<(usize, usize), CallTarget>,
    struct_init_names: HashMap<(usize, usize), String>,
    enum_variant_types: HashMap<(usize, usize), String>,
    closure_ids: HashMap<(usize, usize), String>,
    fn_value_refs: HashMap<(usize, usize), String>,
    dyn_coercions: HashMap<(usize, usize), (String, String)>,
    spawn_ids: HashMap<(usize, usize), String>,
    dyn_traits: BTreeMap<String, Vec<DynTraitMethod>>,
    dyn_vtable_impls: BTreeMap<(String, String), Type>,
    scopes: Vec<HashMap<String, VarInfo>>,
    closure_captures: Vec<(usize, BTreeMap<String, Type>)>,
    parallel_scopes: Vec<usize>,
    parallel_borrows: Vec<Vec<(String, bool)>>,
    spawn_captures: Vec<(usize, usize, BTreeMap<String, SpawnCapture>)>,
    current_return: Type,
    current_self_ty: Option<Type>,
    current_type_subst: BTreeMap<String, Type>,
    loop_depth: usize,
    unsafe_depth: usize,
    needs_math: bool,
    needs_threads: bool,
    uses_ml: bool,
}

impl Checker {
    pub(super) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(super) fn pop_scope(&mut self) {
        if let Some(scope) = self.scopes.pop() {
            for (_, info) in scope {
                if let Some((owner_name, is_mut_borrow)) = info.borrows_from {
                    self.release_borrow(&owner_name, is_mut_borrow);
                }
            }
        }
    }

    pub(super) fn insert_var(&mut self, name: String, info: VarInfo) {
        if let Some(scope) = self.scopes.last_mut() {
            if let Some(old) = scope.insert(name, info) {
                if let Some((owner_name, is_mut)) = old.borrows_from {
                    self.release_borrow(&owner_name, is_mut);
                }
            }
        }
    }

    pub(super) fn lookup_var(&self, name: &str) -> Option<&VarInfo> {
        self.lookup_var_with_depth(name).map(|(info, _)| info)
    }

    pub(super) fn lookup_var_with_depth(&self, name: &str) -> Option<(&VarInfo, usize)> {
        for (idx, scope) in self.scopes.iter().enumerate().rev() {
            if let Some(info) = scope.get(name) {
                return Some((info, idx));
            }
        }
        None
    }

    pub(super) fn lookup_var_mut(&mut self, name: &str) -> Option<&mut VarInfo> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(info) = scope.get_mut(name) {
                return Some(info);
            }
        }
        None
    }

    pub(super) fn release_borrow(&mut self, owner_name: &str, is_mut_borrow: bool) {
        if let Some(owner) = self.lookup_var_mut(owner_name) {
            if is_mut_borrow {
                owner.mut_borrowed = false;
            } else {
                owner.shared_borrows = owner.shared_borrows.saturating_sub(1);
            }
        }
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
        (TypeExprKind::Named(name, args), Type::Option(inner))
            if name == "Option" && args.len() == 1 =>
        {
            unify_type_expr(&args[0], inner, map);
        }
        (TypeExprKind::Named(name, args), Type::Vec(inner)) if name == "Vec" && args.len() == 1 => {
            unify_type_expr(&args[0], inner, map);
        }
        (TypeExprKind::Named(name, args), Type::Box(inner)) if name == "Box" && args.len() == 1 => {
            unify_type_expr(&args[0], inner, map);
        }
        (TypeExprKind::Named(name, args), Type::HashMap(k, v))
            if name == "HashMap" && args.len() == 2 =>
        {
            unify_type_expr(&args[0], k, map);
            unify_type_expr(&args[1], v, map);
        }
        (TypeExprKind::Named(name, args), Type::Result(ok, err))
            if name == "Result" && args.len() == 2 =>
        {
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
            TypeExprKind::Fn {
                params: tp,
                ret: tr,
            },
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
    matches!(name, "Channel" | "Mutex" | "Tensor" | "Tape" | "Var")
        || builtin_impl_type(name).is_some()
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
