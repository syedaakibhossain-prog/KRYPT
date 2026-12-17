//! Forward may-be-moved analysis. A binding is usable only when every
//! incoming reachable path owns it. Reassignment kills the previous move.
use crate::cfg::ControlFlowGraph;
use crate::span::{Diagnostic, NodeId, Span};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct LocalId(usize);

enum Effect {
    Read(LocalId, Span),
    Move(LocalId, Span),
    Initialize(LocalId),
}

#[derive(Default)]
pub(super) struct Moves {
    pub site: Option<NodeId>,
    names: Vec<String>,
    effects: HashMap<NodeId, Vec<Effect>>,
}

impl Moves {
    pub fn bind(&mut self, name: &str) -> LocalId {
        let id = LocalId(self.names.len());
        self.names.push(name.into());
        if self.site.is_some() {
            self.initialize(id);
        }
        id
    }

    fn record(&mut self, effect: Effect) {
        let site = self
            .site
            .expect("ownership effect outside a checked statement");
        self.effects.entry(site).or_default().push(effect);
    }

    pub fn read(&mut self, id: LocalId, span: Span) {
        self.record(Effect::Read(id, span));
    }
    pub fn consume(&mut self, id: LocalId, span: Span) {
        self.record(Effect::Move(id, span));
    }
    pub fn initialize(&mut self, id: LocalId) {
        self.record(Effect::Initialize(id));
    }

    pub fn check(&self, cfg: &ControlFlowGraph) -> Result<(), Diagnostic> {
        // Absence of a block is unreachable; an empty set means reachable
        // with every value initialized. Keep one witness span per move.
        let entry = ControlFlowGraph::ENTRY;
        let mut incoming = HashMap::from([(entry, HashMap::<LocalId, Span>::new())]);
        let mut work = VecDeque::from([entry]);
        while let Some(block_id) = work.pop_front() {
            let mut state = incoming[&block_id].clone();
            let block = cfg.block(block_id);
            for site in block
                .statements
                .iter()
                .copied()
                .chain(block.terminator.operand())
            {
                let Some(effects) = self.effects.get(&site) else {
                    continue;
                };
                for effect in effects {
                    match *effect {
                        Effect::Read(id, span) => {
                            if let Some(moved) = state.get(&id) {
                                let name = &self.names[id.0];
                                return Err(Diagnostic::error(format!(
                                    "use of moved value '{}' (moved on a reachable path at line {})",
                                    name, moved.line),span).with_code("K0301").with_hint(
                                    "borrow the value or reinitialize it before this use on every path, including later iterations"));
                            }
                        }
                        Effect::Move(id, span) => {
                            state.insert(id, span);
                        }
                        Effect::Initialize(id) => {
                            state.remove(&id);
                        }
                    }
                }
            }
            block.terminator.for_each_successor(|next| {
                let first = !incoming.contains_key(&next);
                let dest = incoming.entry(next).or_default();
                let old = dest.len();
                for (&id, &span) in &state {
                    dest.entry(id).or_insert(span);
                }
                if first || dest.len() != old {
                    work.push_back(next);
                }
            });
        }
        Ok(())
    }
}
