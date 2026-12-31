//! Exercise the second reader with copies of the compiler's inputs.
use super::*;
use crate::steps::{compiler_test::with_compiler, read as records, Code};
use rustc_borrowck::consumers::BorrowIndex;

#[test]
fn losing_the_same_break_on_both_sides_still_fails() {
    with_compiler("50/line_breaks", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let rows = records(tcx, &mut file);
        let r = rows
            .iter()
            .find(|r| r.name == "detached_semicolon")
            .unwrap();
        let f = r.written.as_ref().ok().unwrap();
        let s = f.iteration.as_ref().unwrap();
        let history = || source::evaluate(&file, f, s).unwrap();
        let both = |h: &History| compare(&file, s, h, h);
        both(&history()).unwrap();
        let mut lost = history();
        let end = lost.newlines.iter_mut().find(|n| n.row == 19).unwrap();
        assert_eq!(end.at, Boundary::Gap(Point::After));
        end.at = Boundary::Unfinished;
        assert!(both(&lost).is_err());
        let mut lost = history();
        lost.questions.pop();
        assert!(both(&lost).is_err());
        let mut lost = history();
        lost.questions[1].cases.pop();
        assert!(both(&lost).is_err());
        let mut lost = history();
        lost.ports
            .iter_mut()
            .find(|p| p.here.at == Point::Test)
            .unwrap()
            .outgoing
            .pop();
        assert!(both(&lost).is_err());
    });
}

#[test]
fn every_generated_role_and_conflict_must_agree() {
    with_compiler("50/line_breaks", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let rows = records(tcx, &mut file);
        let r = rows
            .iter()
            .find(|r| r.name == "detached_semicolon")
            .unwrap();
        let Ok(Code::Loop(program)) = &r.lowered else {
            panic!()
        };
        let facts = get_body_with_borrowck_facts(tcx, r.def);
        let outline = outline::read(tcx, &file, r.def).unwrap();
        let attempt = |b| skeleton::read(tcx, &file, b, &outline);
        let b = &facts.body;
        assert_eq!(attempt(b).unwrap(), program.schedule);

        let mut raw = facts.input_facts.as_deref().unwrap().clone();
        no_conflicts(facts, &raw).unwrap();
        raw.loan_invalidated_at
            .push((raw.cfg_edge[0].0, BorrowIndex::ZERO));
        assert!(no_conflicts(facts, &raw).is_err());

        let mut changed = b.clone();
        let written = changed
            .local_decls
            .iter()
            .find(|d| {
                d.ty.is_unit()
                    && file.site(d.source_info.span) == Some(outline.syntax.expression)
                    && !d.source_info.span.from_expansion()
            })
            .unwrap()
            .source_info
            .span;
        let generated = changed
            .local_decls
            .iter_mut()
            .find(|d| {
                d.ty.is_unit()
                    && file.site(d.source_info.span) == Some(outline.syntax.expression)
                    && d.source_info.span.from_expansion()
            })
            .unwrap();
        generated.source_info.span = written;
        assert!(attempt(&changed).is_err());

        let mut changed = b.clone();
        let (&(bb, _), _) = program
            .schedule
            .choices
            .iter()
            .find(|(_, label)| **label == Leg::Back)
            .unwrap();
        changed.basic_blocks.as_mut()[bb].terminator_mut().kind = T::Goto {
            target: mir::START_BLOCK,
        };
        assert!(attempt(&changed).is_err());

        let mut changed = b.clone();
        let cleanup = changed
            .basic_blocks
            .as_mut()
            .iter_mut()
            .find(|d| d.is_cleanup && matches!(d.terminator().kind, T::Drop { .. }))
            .unwrap();
        cleanup.terminator_mut().kind = T::UnwindResume;
        assert!(attempt(&changed).is_err());

        let mut changed = b.clone();
        let at = *program.schedule.moves.keys().next().unwrap();
        let S::Assign(a) = &mut changed.basic_blocks.as_mut_preserves_cfg()[at.block].statements
            [at.statement_index]
            .kind
        else {
            panic!()
        };
        let Rvalue::Use(Operand::Move(place)) = a.1 else {
            panic!()
        };
        a.1 = Rvalue::Use(Operand::Copy(place));
        assert!(attempt(&changed).is_err());
    });
}
