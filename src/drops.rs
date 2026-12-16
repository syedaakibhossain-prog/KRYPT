//! Resolve cleanup obligations before emitting C. Runtime flags still decide
//! whether a particular binding was moved along the path taken at runtime.
use crate::hir::{FnTypeInfo, Stmt, StmtKind};
use crate::span::NodeId;
use crate::types::{EnumInfo, StructInfo};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cleanup {
    Function,
    Scopes(usize),
}

#[derive(Debug, Clone, Default)]
pub struct DropPlan {
    /// Locals and discarded expression results that require destruction.
    pub owned: HashSet<NodeId>,
    /// Exits that bypass the ordinary end of a lexical scope.
    pub exits: HashMap<NodeId, Cleanup>,
}

impl DropPlan {
    pub(crate) fn elaborate(
        body: &[Stmt],
        info: &FnTypeInfo,
        structs: &BTreeMap<String, StructInfo>,
        enums: &BTreeMap<String, EnumInfo>,
    ) -> Self {
        let mut plan = Self::default();
        let mut pending = vec![(body, 0usize)];
        while let Some((block, depth)) = pending.pop() {
            for stmt in block {
                let id = stmt.span.id;
                match &stmt.kind {
                    StmtKind::Let { ty, .. } => {
                        if ty.needs_drop(structs, enums) {
                            plan.owned.insert(id);
                        }
                    }
                    StmtKind::Expr(expr) => {
                        if info
                            .expr_types
                            .get(&expr.span.id)
                            .is_some_and(|node| node.ty.needs_drop(structs, enums))
                        {
                            plan.owned.insert(id);
                        }
                    }
                    StmtKind::Break | StmtKind::Continue => {
                        debug_assert!(depth > 0);
                        plan.exits.insert(id, Cleanup::Scopes(depth));
                    }
                    StmtKind::Return(_) => {
                        plan.exits.insert(id, Cleanup::Function);
                    }
                    StmtKind::While { body, .. } | StmtKind::For { body, .. } => {
                        // Iterator storage survives continue and is released
                        // after the loop on both exhaustion and break.
                        pending.push((body, 1));
                    }
                    StmtKind::Unsafe { body } | StmtKind::Parallel { body } => {
                        pending.push((body, depth + 1))
                    }
                    StmtKind::If {
                        branches,
                        else_body,
                    } => {
                        for (_, body) in branches {
                            pending.push((body, depth + 1));
                        }
                        if let Some(body) = else_body {
                            pending.push((body, depth + 1));
                        }
                    }
                    StmtKind::Match { arms, .. } => {
                        // One scope for the scrutinee and one for the arm.
                        for arm in arms {
                            pending.push((&arm.body, depth + 2));
                        }
                    }
                    StmtKind::Assign { .. } => {}
                }
            }
        }
        plan
    }
}
