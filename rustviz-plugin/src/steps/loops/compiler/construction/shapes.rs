//! An instruction's role in the control comparison. Both readers
//! subsequently use the actual operands and types from analysis
//! MIR. In particular raw regions cannot stand for NLL regions.
use super::*;
use mir::{
    visit::{PlaceContext, Visitor},
    Local,
};

#[derive(PartialEq, Eq, Debug, Default)]
struct Uses(Vec<(Local, PlaceContext)>);

impl<'tcx> Visitor<'tcx> for Uses {
    fn visit_local(&mut self, local: Local, ctxt: PlaceContext, _: Location) {
        self.0.push((local, ctxt))
    }
}

#[derive(PartialEq, Eq, Debug)]
enum Shape {
    Copy,
    Move,
    Unit(Local),
    Constant,
    Ref(mir::BorrowKind),
    Cast,
    Binary(mir::BinOp),
    Unary(mir::UnOp),
    Tag,
    Aggregate,
    Project,
    Read,
    Live,
    Dead,
    Mention,
    Ascribe,
    Nop,
    Goto,
    Switch(Vec<u128>),
    Resume,
    Terminate,
    Return,
    Unreachable,
    Drop(bool),
    Call(usize),
    Assert(bool),
    FalseEdge,
    Header,
}

fn statement(s: &S<'_>) -> Option<Shape> {
    use Shape::*;
    Some(match s {
        S::Assign(a) => match &a.1 {
            Rvalue::Use(Operand::Copy(_)) => Copy,
            Rvalue::Use(Operand::Move(_)) => Move,
            Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit() => Unit(a.0.as_local()?),
            Rvalue::Use(Operand::Constant(_)) => Constant,
            Rvalue::Ref(_, k, _) => Ref(*k),
            Rvalue::Cast(..) => Cast,
            Rvalue::BinaryOp(op, _) => Binary(*op),
            Rvalue::UnaryOp(op, _) => Unary(*op),
            Rvalue::Discriminant(_) => Tag,
            Rvalue::Aggregate(..) => Aggregate,
            Rvalue::CopyForDeref(_) => Project,
            _ => return None,
        },
        S::FakeRead(_) => Read,
        S::StorageLive(_) => Live,
        S::StorageDead(_) => Dead,
        S::PlaceMention(_) => Mention,
        S::AscribeUserType(..) => Ascribe,
        S::Nop => Nop,
        _ => return None,
    })
}

fn terminator(t: &T<'_>) -> Option<Shape> {
    use Shape::*;
    Some(match t {
        T::Goto { .. } => Goto,
        T::SwitchInt { targets, .. } => Switch(targets.iter().map(|(k, _)| k).collect()),
        T::UnwindResume => Resume,
        T::UnwindTerminate(_) => Terminate,
        T::Return => Return,
        T::Unreachable => Unreachable,
        T::Drop { replace, .. } => Drop(*replace),
        T::Call {
            args,
            target: Some(_),
            ..
        } => Call(args.len()),
        T::Assert { expected, .. } => Assert(*expected),
        T::FalseEdge { .. } => FalseEdge,
        T::FalseUnwind { .. } => Header,
        _ => return None,
    })
}

#[derive(PartialEq, Eq, Debug)]
pub(super) struct Instruction {
    pub info: SourceInfo,
    shape: Shape,
    uses: Uses,
    cleanup: bool,
    unwind: Option<mir::UnwindAction>,
}

impl Instruction {
    pub(super) fn is_header(&self) -> bool {
        self.shape == Shape::Header
    }
    pub(super) fn silent(&self) -> bool {
        self.shape == Shape::Goto
    }
}

pub(super) struct Graph {
    pub locals: Vec<(SourceInfo, bool, bool, bool, bool)>,
    pub nodes: BTreeMap<Location, (Instruction, Vec<Location>)>,
}

impl Graph {
    pub(super) fn read(body: &Body<'_>) -> Option<Self> {
        let locals = body
            .local_decls
            .iter()
            .map(|d| {
                (
                    d.source_info,
                    d.mutability.is_mut(),
                    d.ty.is_unit(),
                    d.ty.is_never(),
                    d.is_user_variable(),
                )
            })
            .collect();
        let mut nodes = BTreeMap::new();
        for &block in body.basic_blocks.reverse_postorder() {
            let row = &body[block];
            for (statement_index, s) in row.statements.iter().enumerate() {
                let at = Location {
                    block,
                    statement_index,
                };
                let mut uses = Uses::default();
                uses.visit_statement(s, at);
                nodes.insert(
                    at,
                    (
                        Instruction {
                            info: s.source_info,
                            shape: statement(&s.kind)?,
                            uses,
                            cleanup: row.is_cleanup,
                            unwind: None,
                        },
                        vec![at.successor_within_block()],
                    ),
                );
            }
            let t = row.terminator();
            let at = body.terminator_loc(block);
            let mut uses = Uses::default();
            uses.visit_terminator(t, at);
            let unwind = t.unwind().map(|u| match u {
                mir::UnwindAction::Cleanup(_) => mir::UnwindAction::Cleanup(mir::START_BLOCK),
                u => *u,
            });
            let successors = t
                .successors()
                .map(|block| Location {
                    block,
                    statement_index: 0,
                })
                .collect();
            nodes.insert(
                at,
                (
                    Instruction {
                        info: t.source_info,
                        shape: terminator(&t.kind)?,
                        uses,
                        cleanup: row.is_cleanup,
                        unwind,
                    },
                    successors,
                ),
            );
        }
        Some(Self { locals, nodes })
    }
}
