//! Typed high-level representation, scoped to one concrete function body.
use crate::ast::{self, AssignOp, AssignTarget, Expr, ForIter, Pattern, ReceiverKind};
use crate::span::{NodeId, Span};
use crate::types::Type;
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone)]
pub struct TypedNode {
    pub span: Span,
    pub ty: Type,
}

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
    Native(&'static crate::stdlib::Native),
    Builtin(String),
}

#[derive(Debug, Clone, Default)]
pub struct FnTypeInfo {
    pub drops: crate::drops::DropPlan,
    pub loop_elements: HashMap<NodeId, Type>,
    pub exhaustive_matches: BTreeSet<NodeId>,
    pub expr_types: HashMap<NodeId, TypedNode>,
    pub let_types: HashMap<NodeId, TypedNode>,
    pub call_targets: HashMap<NodeId, CallTarget>,
    pub struct_init_names: HashMap<NodeId, String>,
    pub enum_variant_types: HashMap<NodeId, String>,
    pub closure_ids: HashMap<NodeId, String>,
    pub fn_value_refs: HashMap<NodeId, String>,
    pub dyn_coercions: HashMap<NodeId, (String, String)>,
    pub spawn_ids: HashMap<NodeId, String>,
}

/// Statement-level HIR. Expressions retain their syntax with types, coercions
/// and resolved call targets keyed by NodeId in the enclosing FnTypeInfo.
pub type Block = Vec<Stmt>;

#[derive(Debug, Clone)]
pub struct Stmt {
    pub span: Span,
    pub kind: StmtKind,
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum StmtKind {
    Let {
        name: String,
        is_mut: bool,
        ty: Type,
        value: Expr,
    },
    Assign {
        target: AssignTarget,
        op: AssignOp,
        value: Expr,
    },
    Return(Option<Expr>),
    If {
        branches: Vec<(Expr, Block)>,
        else_body: Option<Block>,
    },
    While {
        cond: Expr,
        body: Block,
    },
    For {
        var: String,
        element: Type,
        iter: ForIter,
        body: Block,
    },
    Match {
        scrutinee: Expr,
        arms: Vec<MatchArm>,
        exhaustive: bool,
    },
    Unsafe {
        body: Block,
    },
    Parallel {
        body: Block,
    },
    Break,
    Continue,
    Expr(Expr),
}

impl FnTypeInfo {
    pub(crate) fn lower(&self, statements: Vec<ast::Stmt>) -> Block {
        use ast::StmtKind as A;
        use StmtKind as H;
        statements
            .into_iter()
            .map(|ast::Stmt { span, kind }| {
                let kind = match kind {
                    A::Let {
                        name,
                        is_mut,
                        value,
                        ..
                    } => H::Let {
                        name,
                        is_mut,
                        value,
                        ty: self.let_types[&span.id].ty.clone(),
                    },
                    A::Assign { target, op, value } => H::Assign { target, op, value },
                    A::Return(value) => H::Return(value),
                    A::If {
                        branches,
                        else_body,
                    } => H::If {
                        branches: branches
                            .into_iter()
                            .map(|(cond, b)| (cond, self.lower(b)))
                            .collect(),
                        else_body: else_body.map(|b| self.lower(b)),
                    },
                    A::While { cond, body } => H::While {
                        cond,
                        body: self.lower(body),
                    },
                    A::For { var, iter, body } => H::For {
                        var,
                        iter,
                        element: self.loop_elements[&span.id].clone(),
                        body: self.lower(body),
                    },
                    A::Match { scrutinee, arms } => H::Match {
                        scrutinee,
                        arms: arms
                            .into_iter()
                            .map(|arm| MatchArm {
                                pattern: arm.pattern,
                                span: arm.span,
                                body: self.lower(arm.body),
                            })
                            .collect(),
                        exhaustive: self.exhaustive_matches.contains(&span.id),
                    },
                    A::Unsafe { body } => H::Unsafe {
                        body: self.lower(body),
                    },
                    A::Parallel { body } => H::Parallel {
                        body: self.lower(body),
                    },
                    A::Break => H::Break,
                    A::Continue => H::Continue,
                    A::Expr(expr) => H::Expr(expr),
                };
                Stmt { span, kind }
            })
            .collect()
    }
}
