use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ast::*;
use crate::span::{Diagnostic, Span};
use crate::types::{EnumInfo, FnSig, StructInfo, Type, VariantInfo};

#[derive(Debug, Clone)]
pub struct CheckedModule {
    pub structs: BTreeMap<String, StructInfo>,
    pub enums: BTreeMap<String, EnumInfo>,
    pub fns: BTreeMap<String, FnSig>,
    pub option_types: BTreeSet<Type>,
    pub result_types: BTreeSet<(Type, Type)>,
    pub expr_types: HashMap<(usize, usize), Type>,
    pub let_types: HashMap<(usize, usize), Type>,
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
    /// If this variable is a reference (`&T` or `&mut T`), track which owner variable it borrows from.
    borrows_from: Option<(String, bool)>,
}

pub fn check(module: &Module) -> Result<CheckedModule, Diagnostic> {
    let mut checker = Checker {
        structs: BTreeMap::new(),
        enums: BTreeMap::new(),
        fns: BTreeMap::new(),
        variant_to_enum: HashMap::new(),
        option_types: BTreeSet::new(),
        result_types: BTreeSet::new(),
        expr_types: HashMap::new(),
        let_types: HashMap::new(),
        scopes: Vec::new(),
        current_return: Type::Unit,
        loop_depth: 0,
    };

    checker.collect_definitions(module)?;
    checker.check_module_bodies(module)?;

    Ok(CheckedModule {
        structs: checker.structs,
        enums: checker.enums,
        fns: checker.fns,
        option_types: checker.option_types,
        result_types: checker.result_types,
        expr_types: checker.expr_types,
        let_types: checker.let_types,
    })
}

struct Checker {
    structs: BTreeMap<String, StructInfo>,
    enums: BTreeMap<String, EnumInfo>,
    fns: BTreeMap<String, FnSig>,
    variant_to_enum: HashMap<String, String>,
    option_types: BTreeSet<Type>,
    result_types: BTreeSet<(Type, Type)>,
    expr_types: HashMap<(usize, usize), Type>,
    let_types: HashMap<(usize, usize), Type>,
    scopes: Vec<HashMap<String, VarInfo>>,
    current_return: Type,
    loop_depth: usize,
}

impl Checker {
    fn collect_definitions(&mut self, module: &Module) -> Result<(), Diagnostic> {
        // First pass: register struct and enum names so field/param types can reference them
        for item in &module.items {
            match item {
                Item::Struct(s) => {
                    if self.structs.contains_key(&s.name) || self.enums.contains_key(&s.name) {
                        return Err(Diagnostic::error(
                            format!("duplicate type definition '{}'", s.name),
                            s.span,
                        ));
                    }
                    self.structs.insert(
                        s.name.clone(),
                        StructInfo {
                            name: s.name.clone(),
                            fields: Vec::new(),
                        },
                    );
                }
                Item::Enum(e) => {
                    if self.structs.contains_key(&e.name) || self.enums.contains_key(&e.name) {
                        return Err(Diagnostic::error(
                            format!("duplicate type definition '{}'", e.name),
                            e.span,
                        ));
                    }
                    self.enums.insert(
                        e.name.clone(),
                        EnumInfo {
                            name: e.name.clone(),
                            variants: Vec::new(),
                        },
                    );
                }
                Item::Fn(_) => {}
            }
        }

        // Second pass: resolve struct fields, enum variants, and function signatures
        for item in &module.items {
            match item {
                Item::Struct(s) => {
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
                Item::Enum(e) => {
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
                                format!("variant name '{}' is reserved for built-in Option/Result", v.name),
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
                Item::Fn(f) => {
                    if self.fns.contains_key(&f.name) || is_builtin_fn(&f.name) {
                        return Err(Diagnostic::error(
                            format!("duplicate function definition '{}'", f.name),
                            f.span,
                        ));
                    }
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
                    self.fns.insert(
                        f.name.clone(),
                        FnSig {
                            name: f.name.clone(),
                            params,
                            return_type: ret,
                        },
                    );
                }
            }
        }

        // Check main signature if present
        if let Some(main_sig) = self.fns.get("main") {
            if !main_sig.params.is_empty() {
                return Err(Diagnostic::error(
                    "'main' function cannot take parameters in v0.1",
                    Span::default(),
                ));
            }
            if !matches!(main_sig.return_type, Type::Unit | Type::I64 | Type::I32) {
                return Err(Diagnostic::error(
                    format!(
                        "'main' must return '()', 'i32', or 'i64', found '{}'",
                        main_sig.return_type
                    ),
                    Span::default(),
                ));
            }
        }

        Ok(())
    }

    fn resolve_type(&self, t: &TypeExpr) -> Result<Type, Diagnostic> {
        match &t.kind {
            TypeExprKind::Unit => Ok(Type::Unit),
            TypeExprKind::Ref { is_mut, inner } => {
                let inner_ty = self.resolve_type(inner)?;
                Ok(Type::Ref {
                    is_mut: *is_mut,
                    inner: Box::new(inner_ty),
                })
            }
            TypeExprKind::Named(name, args) => match name.as_str() {
                "Option" => {
                    if args.len() != 1 {
                        return Err(Diagnostic::error(
                            "Option[...] expects exactly 1 type argument",
                            t.span,
                        ));
                    }
                    Ok(Type::Option(Box::new(self.resolve_type(&args[0])?)))
                }
                "Result" => {
                    if args.len() != 2 {
                        return Err(Diagnostic::error(
                            "Result[..., ...] expects exactly 2 type arguments",
                            t.span,
                        ));
                    }
                    Ok(Type::Result(
                        Box::new(self.resolve_type(&args[0])?),
                        Box::new(self.resolve_type(&args[1])?),
                    ))
                }
                _ => {
                    if !args.is_empty() {
                        return Err(Diagnostic::error(
                            format!("type '{}' does not take generic arguments in v0.1", name),
                            t.span,
                        ));
                    }
                    match name.as_str() {
                        "bool" => Ok(Type::Bool),
                        "i8" => Ok(Type::I8),
                        "i16" => Ok(Type::I16),
                        "i32" => Ok(Type::I32),
                        "i64" => Ok(Type::I64),
                        "u8" => Ok(Type::U8),
                        "u16" => Ok(Type::U16),
                        "u32" => Ok(Type::U32),
                        "u64" => Ok(Type::U64),
                        "f32" => Ok(Type::F32),
                        "f64" => Ok(Type::F64),
                        "str" => Ok(Type::Str),
                        "String" => Ok(Type::OwnedString),
                        _ if self.structs.contains_key(name) => Ok(Type::Struct(name.clone())),
                        _ if self.enums.contains_key(name) => Ok(Type::Enum(name.clone())),
                        _ => Err(Diagnostic::error(
                            format!("unknown type '{}'", name),
                            t.span,
                        )),
                    }
                }
            },
        }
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
            Type::Ref { inner, .. } => self.register_generic_type(inner),
            _ => {}
        }
    }

    fn check_module_bodies(&mut self, module: &Module) -> Result<(), Diagnostic> {
        for item in &module.items {
            if let Item::Fn(f) = item {
                self.check_fn(f)?;
            }
        }
        Ok(())
    }

    fn check_fn(&mut self, f: &FnDef) -> Result<(), Diagnostic> {
        let sig = self.fns.get(&f.name).unwrap().clone();
        self.current_return = sig.return_type.clone();
        self.scopes.clear();
        self.push_scope();

        for (p, (_, ty)) in f.params.iter().zip(sig.params.iter()) {
            self.insert_var(
                p.name.clone(),
                VarInfo {
                    ty: ty.clone(),
                    is_mut: p.is_mut,
                    state: OwnershipState::Owned,
                    shared_borrows: 0,
                    mut_borrowed: false,
                    borrows_from: None,
                },
            );
        }

        let returns_on_all_paths = self.check_block(&f.body)?;
        self.pop_scope();

        if self.current_return != Type::Unit && !returns_on_all_paths {
            return Err(Diagnostic::error(
                format!(
                    "function '{}' must return '{}' on all control-flow paths",
                    f.name, self.current_return
                ),
                f.span,
            ));
        }

        Ok(())
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        if let Some(scope) = self.scopes.pop() {
            // Release any borrows held by reference variables declared in this scope
            for (_, info) in scope {
                if let Some((owner_name, is_mut_borrow)) = info.borrows_from {
                    self.release_borrow(&owner_name, is_mut_borrow);
                }
            }
        }
    }

    fn insert_var(&mut self, name: String, info: VarInfo) {
        if let Some(scope) = self.scopes.last_mut() {
            // If shadowing a reference in the same scope, release its borrow first
            if let Some(old) = scope.insert(name, info) {
                if let Some((owner_name, is_mut)) = old.borrows_from {
                    self.release_borrow(&owner_name, is_mut);
                }
            }
        }
    }

    fn lookup_var(&self, name: &str) -> Option<&VarInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(info) = scope.get(name) {
                return Some(info);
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

    /// Returns true if all paths in the block definitely diverge (`return`/`break`/`continue`).
    fn check_block(&mut self, stmts: &[Stmt]) -> Result<bool, Diagnostic> {
        self.push_scope();
        let mut diverges = false;
        for stmt in stmts {
            if diverges {
                // Still check remaining statements or warn? Check them so errors aren't hidden.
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

                // If initializing a named reference (`let r = &x` or `let r = &mut x`), track persistent borrow
                let mut borrows_from = None;
                let val_ty = if let ExprKind::Borrow {
                    is_mut: borrow_mut,
                    expr: inner,
                } = &value.kind
                {
                    let inner_ty = self.check_persistent_borrow(inner, *borrow_mut, value.span, &mut borrows_from)?;
                    let ref_ty = Type::Ref {
                        is_mut: *borrow_mut,
                        inner: Box::new(inner_ty),
                    };
                    self.record_expr_type(value.span, ref_ty.clone());
                    ref_ty
                } else {
                    self.check_expr(value, annotated.as_ref())?
                };

                let final_ty = if let Some(expected) = annotated {
                    self.expect_type(&expected, &val_ty, value.span)?;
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

                self.insert_var(
                    name.clone(),
                    VarInfo {
                        ty: final_ty,
                        is_mut: *is_mut,
                        state: OwnershipState::Owned,
                        shared_borrows: 0,
                        mut_borrowed: false,
                        borrows_from,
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
                        if let ExprKind::Borrow { .. } = &expr.kind {
                            if let ExprKind::Borrow { expr: inner, .. } = &expr.kind {
                                if matches!(inner.kind, ExprKind::Var(_)) {
                                    return Err(Diagnostic::error(
                                        "cannot return a reference to a local variable",
                                        expr.span,
                                    )
                                    .with_hint("return an owned value instead of '&'"));
                                }
                            }
                        }
                        let ty = self.check_expr(expr, Some(&expected))?;
                        self.expect_type(&expected, &ty, expr.span)?;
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
                } else {
                    self.restore_states(&base_snapshot);
                    // Wait: if there is no else branch and a branch moved a var, merge with base
                    // Already merged into merged_states starting from base_snapshot.
                }

                self.restore_states(&merged_states);
                Ok(all_return)
            }
            StmtKind::While { cond, body } => {
                let cond_ty = self.check_expr(cond, Some(&Type::Bool))?;
                self.expect_type(&Type::Bool, &cond_ty, cond.span)?;
                self.loop_depth += 1;
                self.check_block(body)?;
                self.loop_depth -= 1;
                Ok(false)
            }
            StmtKind::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let start_ty = self.check_expr(start, Some(&Type::I64))?;
                self.expect_type(&Type::I64, &start_ty, start.span)?;
                let end_ty = self.check_expr(end, Some(&Type::I64))?;
                self.expect_type(&Type::I64, &end_ty, end.span)?;

                self.push_scope();
                self.insert_var(
                    var.clone(),
                    VarInfo {
                        ty: Type::I64,
                        is_mut: false,
                        state: OwnershipState::Owned,
                        shared_borrows: 0,
                        mut_borrowed: false,
                        borrows_from: None,
                    },
                );
                self.loop_depth += 1;
                self.check_block(body)?;
                self.loop_depth -= 1;
                self.pop_scope();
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
                let mut all_return = true;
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

    fn bind_pattern(&mut self, pattern: &Pattern, scrut_ty: &Type, span: Span) -> Result<(), Diagnostic> {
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
                // Could be a unit enum variant (e.g., `None`, `Point`) or a catch-all variable binding!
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
                self.insert_var(
                    name.clone(),
                    VarInfo {
                        ty: base_ty.clone(),
                        is_mut: false,
                        state: OwnershipState::Owned,
                        shared_borrows: 0,
                        mut_borrowed: false,
                        borrows_from: None,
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
        self.insert_var(
            name.to_string(),
            VarInfo {
                ty,
                is_mut: false,
                state: OwnershipState::Owned,
                shared_borrows: 0,
                mut_borrowed: false,
                borrows_from: None,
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
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot dereference non-reference type '{}'", other),
                            span,
                        ));
                    }
                }
            }
            AssignTarget::Field { object, field } => {
                if let ExprKind::Var(name) = &object.kind {
                    let info = self.lookup_var(name).cloned().ok_or_else(|| {
                        Diagnostic::error(format!("cannot find variable '{}'", name), object.span)
                    })?;
                    self.ensure_usable(name, object.span)?;
                    match &info.ty {
                        Type::Ref { is_mut: true, .. } => {}
                        Type::Ref { is_mut: false, .. } => {
                            return Err(Diagnostic::error(
                                format!("cannot mutate field '{}' through immutable reference", field),
                                span,
                            ));
                        }
                        _ => {
                            if !info.is_mut {
                                return Err(Diagnostic::error(
                                    format!("cannot mutate field '{}' of immutable variable '{}'", field, name),
                                    span,
                                ));
                            }
                            if info.shared_borrows > 0 || info.mut_borrowed {
                                return Err(Diagnostic::error(
                                    format!("cannot mutate '{}' while it is borrowed", name),
                                    span,
                                ));
                            }
                        }
                    }
                }
                let obj_ty = self.check_expr_borrow_read(object)?;
                let base_ty = match &obj_ty {
                    Type::Ref { inner, .. } => inner.as_ref(),
                    other => other,
                };
                match base_ty {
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
                }
            }
        };

        let val_ty = self.check_expr(value, Some(&target_ty))?;
        self.expect_type(&target_ty, &val_ty, value.span)?;
        if op != AssignOp::Assign && !target_ty.is_numeric() {
            return Err(Diagnostic::error(
                format!("compound assignment requires numeric type, found '{}'", target_ty),
                span,
            ));
        }

        if let AssignTarget::Var(name) = target {
            if op == AssignOp::Assign {
                if let Some(info) = self.lookup_var_mut(name) {
                    info.state = OwnershipState::Owned;
                }
            }
        }
        Ok(())
    }

    fn check_persistent_borrow(
        &mut self,
        inner: &Expr,
        is_mut: bool,
        span: Span,
        out_owner: &mut Option<(String, bool)>,
    ) -> Result<Type, Diagnostic> {
        match &inner.kind {
            ExprKind::Var(name) => {
                self.ensure_usable(name, span)?;
                let info = self.lookup_var(name).cloned().ok_or_else(|| {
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
                            format!("cannot borrow '{}' as mutable because it is already borrowed", name),
                            span,
                        ));
                    }
                    if let Some(v) = self.lookup_var_mut(name) {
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
                    if let Some(v) = self.lookup_var_mut(name) {
                        v.shared_borrows += 1;
                    }
                }
                *out_owner = Some((name.clone(), is_mut));
                self.record_expr_type(inner.span, info.ty.clone());
                Ok(info.ty)
            }
            _ => Err(Diagnostic::error(
                "in Krypt v0.1, persistent borrows '&var' / '&mut var' must target a variable",
                span,
            )),
        }
    }

    /// Reads an expression without moving out of a local variable (used for `.field`, `match`, `&`).
    fn check_expr_borrow_read(&mut self, expr: &Expr) -> Result<Type, Diagnostic> {
        match &expr.kind {
            ExprKind::Var(name) => {
                self.ensure_usable(name, expr.span)?;
                let info = self.lookup_var(name).ok_or_else(|| {
                    Diagnostic::error(format!("cannot find variable '{}'", name), expr.span)
                })?;
                if info.mut_borrowed {
                    return Err(Diagnostic::error(
                        format!("cannot read '{}' while it is mutably borrowed", name),
                        expr.span,
                    ));
                }
                let ty = info.ty.clone();
                self.record_expr_type(expr.span, ty.clone());
                Ok(ty)
            }
            _ => self.check_expr(expr, None),
        }
    }

    fn check_expr(&mut self, expr: &Expr, expected: Option<&Type>) -> Result<Type, Diagnostic> {
        let ty = match &expr.kind {
            ExprKind::Int(_) => {
                if let Some(exp) = expected {
                    if exp.is_integer() {
                        exp.clone()
                    } else {
                        Type::I64
                    }
                } else {
                    Type::I64
                }
            }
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
            ExprKind::Var(name) => {
                if name == "None" {
                    match expected {
                        Some(Type::Option(inner)) => {
                            self.register_generic_type(&Type::Option(inner.clone()));
                            Type::Option(inner.clone())
                        }
                        _ => {
                            return Err(Diagnostic::error(
                                "cannot infer type of 'None'; add a type annotation like ': Option[i64]'",
                                expr.span,
                            ));
                        }
                    }
                } else if let Some(ename) = self.variant_to_enum.get(name).cloned() {
                    let einfo = self.enums.get(&ename).unwrap();
                    let v = einfo.variants.iter().find(|v| &v.name == name).unwrap();
                    if !v.fields.is_empty() {
                        return Err(Diagnostic::error(
                            format!("variant '{}' requires {} argument(s)", name, v.fields.len()),
                            expr.span,
                        ));
                    }
                    Type::Enum(ename)
                } else {
                    self.consume_var(name, expr.span)?
                }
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
                let lty = self.check_expr(left, None)?;
                let rty = self.check_expr(right, Some(&lty))?;
                self.expect_type(&lty, &rty, right.span)?;
                match op {
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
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
                    BinaryOp::Eq | BinaryOp::NotEq => Type::Bool,
                    BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq => {
                        if !lty.is_numeric() {
                            return Err(Diagnostic::error(
                                format!("comparison operator requires numeric types, found '{}'", lty),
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
                // Temporary borrow (e.g., passed as argument to a function call)
                let inner_ty = match &inner.kind {
                    ExprKind::Var(name) => {
                        self.ensure_usable(name, expr.span)?;
                        let info = self.lookup_var(name).cloned().ok_or_else(|| {
                            Diagnostic::error(format!("cannot find variable '{}'", name), expr.span)
                        })?;
                        if *is_mut {
                            if !info.is_mut {
                                return Err(Diagnostic::error(
                                    format!("cannot borrow immutable variable '{}' as mutable", name),
                                    expr.span,
                                ));
                            }
                            if info.mut_borrowed || info.shared_borrows > 0 {
                                return Err(Diagnostic::error(
                                    format!(
                                        "cannot borrow '{}' as mutable because it is already borrowed",
                                        name
                                    ),
                                    expr.span,
                                ));
                            }
                        } else if info.mut_borrowed {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot borrow '{}' as immutable because it is mutably borrowed",
                                    name
                                ),
                                expr.span,
                            ));
                        }
                        self.record_expr_type(inner.span, info.ty.clone());
                        info.ty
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
                            )
                            .with_hint("access fields directly (e.g. 'r.field') or call '.clone()'"));
                        }
                        *pointee
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot dereference non-reference type '{}'", other),
                            expr.span,
                        ));
                    }
                }
            }
            ExprKind::Cast { expr: inner, ty } => {
                let from_ty = self.check_expr(inner, None)?;
                let to_ty = self.resolve_type(ty)?;
                if !(from_ty.is_numeric() || from_ty == Type::Bool) || !to_ty.is_numeric() {
                    return Err(Diagnostic::error(
                        format!("cannot cast '{}' as '{}'", from_ty, to_ty),
                        expr.span,
                    ));
                }
                to_ty
            }
            ExprKind::StructInit { name, fields } => {
                let sinfo = self.structs.get(name).cloned().ok_or_else(|| {
                    Diagnostic::error(format!("unknown struct '{}'", name), expr.span)
                })?;
                if fields.len() != sinfo.fields.len() {
                    return Err(Diagnostic::error(
                        format!(
                            "struct '{}' expects {} field(s), got {}",
                            name,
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
                            format!("duplicate field '{}' in struct '{}'", fname, name),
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
                                format!("struct '{}' has no field '{}'", name, fname),
                                fexpr.span,
                            )
                        })?;
                    let actual_fty = self.check_expr(fexpr, Some(&expected_fty))?;
                    self.expect_type(&expected_fty, &actual_fty, fexpr.span)?;
                }
                Type::Struct(name.clone())
            }
            ExprKind::Field { object, field } => {
                if let ExprKind::Var(ename) = &object.kind {
                    if let Some(einfo) = self.enums.get(ename) {
                        let v = einfo
                            .variants
                            .iter()
                            .find(|v| &v.name == field)
                            .ok_or_else(|| {
                                Diagnostic::error(
                                    format!("enum '{}' has no variant '{}'", ename, field),
                                    expr.span,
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
                                expr.span,
                            ));
                        }
                        let ty = Type::Enum(ename.clone());
                        self.register_generic_type(&ty);
                        self.record_expr_type(expr.span, ty.clone());
                        return Ok(ty);
                    }
                }
                let obj_ty = self.check_expr_borrow_read(object)?;
                let base_ty = match &obj_ty {
                    Type::Ref { inner, .. } => inner.as_ref(),
                    other => other,
                };
                match base_ty {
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
                                    expr.span,
                                )
                            })?;
                        if !fty.is_copy() {
                            return Err(Diagnostic::error(
                                format!(
                                    "cannot move non-Copy field '{}' out of struct '{}'",
                                    field, sname
                                ),
                                expr.span,
                            ));
                        }
                        fty
                    }
                    other => {
                        return Err(Diagnostic::error(
                            format!("cannot access field '{}' on '{}'", field, other),
                            expr.span,
                        ));
                    }
                }
            }
            ExprKind::Call { callee, args } => self.check_call(callee, args, expected, expr.span)?,
            ExprKind::MethodCall {
                receiver,
                method,
                args,
            } => self.check_method_call(receiver, method, args, expr.span)?,
        };

        self.register_generic_type(&ty);
        self.record_expr_type(expr.span, ty.clone());
        Ok(ty)
    }

    fn check_call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&Type>,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        let name = match &callee.kind {
            ExprKind::Var(n) => n.clone(),
            _ => {
                return Err(Diagnostic::error(
                    "callee must be a function or variant name",
                    callee.span,
                ));
            }
        };

        // Built-ins
        match name.as_str() {
            "println" | "print" => {
                if args.is_empty() {
                    if name == "print" {
                        return Err(Diagnostic::error(
                            "print() requires at least 1 argument",
                            span,
                        ));
                    }
                    return Ok(Type::Unit);
                }
                // First argument must be str or String if formatting, or any printable scalar if 1 arg
                let first_ty = self.check_expr_borrow_read(&args[0])?;
                if args.len() > 1 {
                    if first_ty != Type::Str {
                        return Err(Diagnostic::error(
                            "format string in println/print must be a 'str' literal",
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
                let opt = Type::Option(Box::new(inner_ty));
                self.register_generic_type(&opt);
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
                            "cannot infer error type for 'Ok(...)'; annotate function return or variable as Result[T, E]",
                            span,
                        ));
                    }
                };
                let ok_ty = self.check_expr(&args[0], ok_exp)?;
                self.expect_type(ok_exp.unwrap(), &ok_ty, args[0].span)?;
                let res = Type::Result(Box::new(ok_ty), Box::new(err_ty));
                self.register_generic_type(&res);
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
                            "cannot infer Ok type for 'Err(...)'; annotate function return or variable as Result[T, E]",
                            span,
                        ));
                    }
                };
                let err_ty = self.check_expr(&args[0], err_exp)?;
                self.expect_type(err_exp.unwrap(), &err_ty, args[0].span)?;
                let res = Type::Result(Box::new(ok_ty), Box::new(err_ty));
                self.register_generic_type(&res);
                return Ok(res);
            }
            _ => {}
        }

        // Enum tuple-variant constructor?
        if let Some(ename) = self.variant_to_enum.get(&name).cloned() {
            let einfo = self.enums.get(&ename).unwrap().clone();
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
                self.expect_type(expected_ty, &aty, arg.span)?;
            }
            return Ok(Type::Enum(ename));
        }

        // User-defined function
        let sig = self.fns.get(&name).cloned().ok_or_else(|| {
            Diagnostic::error(format!("unknown function '{}'", name), callee.span)
        })?;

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
            self.expect_type(param_ty, &aty, arg.span)?;
        }

        Ok(sig.return_type)
    }

    fn check_method_call(
        &mut self,
        receiver: &Expr,
        method: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Type, Diagnostic> {
        // Static method call: String.from("...") or Enum.Variant(args...)
        if let ExprKind::Var(name) = &receiver.kind {
            if name == "String" && method == "from" {
                if args.len() != 1 {
                    return Err(Diagnostic::error(
                        "String.from(s) expects 1 argument",
                        span,
                    ));
                }
                let aty = self.check_expr(&args[0], Some(&Type::Str))?;
                self.expect_type(&Type::Str, &aty, args[0].span)?;
                return Ok(Type::OwnedString);
            }
            if let Some(einfo) = self.enums.get(name).cloned() {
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
                    self.expect_type(expected_ty, &aty, arg.span)?;
                }
                return Ok(Type::Enum(name.clone()));
            }
        }

        let recv_ty = self.check_expr_borrow_read(receiver)?;
        let base_ty = match &recv_ty {
            Type::Ref { inner, .. } => inner.as_ref(),
            other => other,
        };

        match (base_ty, method) {
            (Type::Str | Type::OwnedString, "len") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".len() takes 0 arguments", span));
                }
                Ok(Type::I64)
            }
            (Type::OwnedString, "clone") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".clone() takes 0 arguments", span));
                }
                Ok(Type::OwnedString)
            }
            (Type::OwnedString, "as_str") => {
                if !args.is_empty() {
                    return Err(Diagnostic::error(".as_str() takes 0 arguments", span));
                }
                Ok(Type::Str)
            }
            (Type::OwnedString, "push_str") => {
                if args.len() != 1 {
                    return Err(Diagnostic::error(".push_str(s) takes 1 argument", span));
                }
                if let ExprKind::Var(vname) = &receiver.kind {
                    let info = self.lookup_var(vname).unwrap().clone();
                    match &info.ty {
                        Type::Ref { is_mut: true, .. } => {}
                        Type::Ref { is_mut: false, .. } => {
                            return Err(Diagnostic::error(
                                "cannot call push_str on immutable '&String'",
                                span,
                            ));
                        }
                        _ => {
                            if !info.is_mut {
                                return Err(Diagnostic::error(
                                    format!("cannot mutate immutable String '{}'", vname),
                                    span,
                                ));
                            }
                            if info.shared_borrows > 0 || info.mut_borrowed {
                                return Err(Diagnostic::error(
                                    format!("cannot mutate '{}' while it is borrowed", vname),
                                    span,
                                ));
                            }
                        }
                    }
                }
                let aty = self.check_expr(&args[0], Some(&Type::Str))?;
                self.expect_type(&Type::Str, &aty, args[0].span)?;
                Ok(Type::Unit)
            }
            _ => Err(Diagnostic::error(
                format!("type '{}' has no method '{}'", recv_ty, method),
                span,
            )),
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
        let info = self.lookup_var(name).unwrap().clone();
        if !info.ty.is_copy() {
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
        Ok(info.ty)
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
            .map(|s| {
                s.iter()
                    .map(|(k, v)| (k.clone(), v.state.clone()))
                    .collect()
            })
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
}

fn is_builtin_fn(name: &str) -> bool {
    matches!(name, "println" | "print" | "assert" | "Some" | "None" | "Ok" | "Err")
}

fn is_printable(ty: &Type) -> bool {
    match ty {
        Type::Bool
        | Type::I8
        | Type::I16
        | Type::I32
        | Type::I64
        | Type::U8
        | Type::U16
        | Type::U32
        | Type::U64
        | Type::F32
        | Type::F64
        | Type::Str
        | Type::OwnedString => true,
        Type::Ref { inner, .. } => matches!(
            inner.as_ref(),
            Type::Bool
                | Type::I8
                | Type::I16
                | Type::I32
                | Type::I64
                | Type::U8
                | Type::U16
                | Type::U32
                | Type::U64
                | Type::F32
                | Type::F64
                | Type::Str
                | Type::OwnedString
        ),
        _ => false,
    }
}
