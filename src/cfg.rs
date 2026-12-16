//! Statement-level control flow. Expressions are atomic at this stage:
//! implicit exits inside expressions (such as ?) stay in the C lowering.
use crate::hir::{Stmt, StmtKind};
use crate::span::NodeId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(usize);

#[derive(Debug, Clone)]
pub struct BasicBlock {
    pub statements: Vec<NodeId>,
    pub terminator: Terminator,
}

#[derive(Debug, Clone)]
pub enum Terminator {
    Goto(BlockId),
    Branch {
        condition: NodeId,
        yes: BlockId,
        no: BlockId,
    },
    Iterate {
        loop_id: NodeId,
        body: BlockId,
        done: BlockId,
    },
    Match {
        scrutinee: NodeId,
        arms: Vec<BlockId>,
        unmatched: Option<BlockId>,
    },
    Return(NodeId),
    Fallthrough,
}

impl Terminator {
    pub fn for_each_successor(&self, mut visit: impl FnMut(BlockId)) {
        use Terminator::*;
        match self {
            Return(_) | Fallthrough => {}
            Goto(next) => visit(*next),
            Branch { yes, no, .. }
            | Iterate {
                body: yes,
                done: no,
                ..
            } => {
                visit(*yes);
                visit(*no);
            }
            Match {
                arms, unmatched, ..
            } => {
                for id in arms.iter().chain(unmatched) {
                    visit(*id);
                }
            }
        }
    }

    pub fn operand(&self) -> Option<NodeId> {
        match self {
            Self::Branch { condition, .. } => Some(*condition),
            Self::Match { scrutinee, .. } => Some(*scrutinee),
            Self::Return(id) => Some(*id),
            // The iterator expression belongs to its preheader.
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ControlFlowGraph {
    blocks: Vec<BasicBlock>,
}

#[derive(Clone, Copy)]
struct LoopTargets {
    header: BlockId,
    exit: BlockId,
}

impl ControlFlowGraph {
    pub const ENTRY: BlockId = BlockId(0);

    pub fn build(body: &[Stmt]) -> Self {
        let mut graph = Self { blocks: Vec::new() };
        let entry = graph.new_block();
        graph.lower(body, entry, None, None);
        graph
    }

    pub fn block(&self, id: BlockId) -> &BasicBlock {
        &self.blocks[id.0]
    }

    pub fn blocks(&self) -> impl Iterator<Item = (BlockId, &BasicBlock)> {
        self.blocks.iter().enumerate().map(|(i, b)| (BlockId(i), b))
    }

    /// Ignore disconnected joins after branches whose arms all return.
    pub fn can_fall_through(&self) -> bool {
        use Terminator::*;
        let mut visited = vec![false; self.blocks.len()];
        let mut pending = vec![Self::ENTRY];
        while let Some(id) = pending.pop() {
            if std::mem::replace(&mut visited[id.0], true) {
                continue;
            }
            if matches!(self.block(id).terminator, Fallthrough) {
                return true;
            }
            self.block(id)
                .terminator
                .for_each_successor(|next| pending.push(next));
        }
        false
    }

    fn new_block(&mut self) -> BlockId {
        let id = BlockId(self.blocks.len());
        self.blocks.push(BasicBlock {
            statements: Vec::new(),
            terminator: Terminator::Fallthrough,
        });
        id
    }

    fn end(&mut self, id: BlockId, terminator: Terminator) {
        self.blocks[id.0].terminator = terminator;
    }

    fn lower(
        &mut self,
        stmts: &[Stmt],
        mut current: BlockId,
        next: Option<BlockId>,
        targets: Option<LoopTargets>,
    ) {
        use StmtKind as S;
        use Terminator as T;
        for stmt in stmts {
            let id = stmt.span.id;
            match &stmt.kind {
                S::Let { .. } | S::Assign { .. } | S::Expr(_) => {
                    self.blocks[current.0].statements.push(id)
                }
                S::Return(_) => return self.end(current, T::Return(id)),
                S::Break | S::Continue => {
                    let loop_targets = targets.expect("loop control checked before lowering");
                    let dest = if matches!(stmt.kind, S::Break) {
                        loop_targets.exit
                    } else {
                        loop_targets.header
                    };
                    self.blocks[current.0].statements.push(id);
                    return self.end(current, T::Goto(dest));
                }
                S::Unsafe { body } | S::Parallel { body } => {
                    let after = self.new_block();
                    self.lower(body, current, Some(after), targets);
                    current = after;
                }
                S::If {
                    branches,
                    else_body,
                } => {
                    let join = self.new_block();
                    for (cond, block) in branches {
                        let yes = self.new_block();
                        let no = self.new_block();
                        self.end(
                            current,
                            T::Branch {
                                condition: cond.span.id,
                                yes,
                                no,
                            },
                        );
                        self.lower(block, yes, Some(join), targets);
                        current = no;
                    }
                    self.lower(
                        else_body.as_deref().unwrap_or_default(),
                        current,
                        Some(join),
                        targets,
                    );
                    current = join;
                }
                S::Match {
                    scrutinee,
                    arms,
                    exhaustive,
                } => {
                    let join = self.new_block();
                    let arms = arms
                        .iter()
                        .map(|arm| {
                            let entry = self.new_block();
                            self.lower(&arm.body, entry, Some(join), targets);
                            entry
                        })
                        .collect();
                    self.end(
                        current,
                        T::Match {
                            scrutinee: scrutinee.span.id,
                            arms,
                            unmatched: (!exhaustive).then_some(join),
                        },
                    );
                    current = join;
                }
                S::While { body, .. } | S::For { body, .. } => {
                    let header = self.new_block();
                    let yes = self.new_block();
                    let exit = self.new_block();
                    let test = if let S::While { cond, .. } = &stmt.kind {
                        T::Branch {
                            condition: cond.span.id,
                            yes,
                            no: exit,
                        }
                    } else {
                        // Iterator setup runs once. Continue advances the iterator.
                        self.blocks[current.0].statements.push(id);
                        T::Iterate {
                            loop_id: id,
                            body: yes,
                            done: exit,
                        }
                    };
                    self.end(current, T::Goto(header));
                    self.end(header, test);
                    self.lower(body, yes, Some(header), Some(LoopTargets { header, exit }));
                    current = exit;
                }
            }
        }
        if let Some(dest) = next {
            self.end(current, T::Goto(dest));
        }
    }
}
