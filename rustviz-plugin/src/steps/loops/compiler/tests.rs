//! Exercise the generated control inventory on copies of G.
use super::*;
use crate::steps::{compiler_test::with_compiler, read as records};

#[test]
fn a_generated_local_and_a_jump_must_belong_to_the_loop() {
    with_compiler("69/line_breaks", |tcx, mut file| {
        let rows = records(tcx, &mut file);
        let r = rows
            .iter()
            .find(|r| r.name == "detached_semicolon")
            .unwrap();
        let program = r.lowered.as_ref().ok().unwrap().iteration.as_ref().unwrap();
        let b = &get_body_with_borrowck_facts(tcx, r.def).body;
        let check = |body| graph(tcx, &file, body, program.syntax.clone(), program.context);
        assert!(check(b).unwrap() == **program);
        let mut changed = b.clone();
        let generated = changed
            .local_decls
            .iter_mut()
            .find(|d| d.ty.is_unit() && program.generated(d.source_info.span))
            .unwrap();
        generated.source_info.span = b.span;
        assert!(check(&changed).is_err());
        let mut changed = b.clone();
        let bb = *program.back.first().unwrap();
        changed.basic_blocks.as_mut()[bb].terminator_mut().kind = T::Goto {
            target: mir::START_BLOCK,
        };
        assert!(check(&changed).is_err());
    });
}

#[test]
fn the_body_and_the_surrounding_code_have_separate_continuations() {
    with_compiler("86/borrow_in_while", |tcx, mut file| {
        let rows = records(tcx, &mut file);
        let mut absent = vec![];
        for r in rows.iter().skip(3) {
            match (&r.written, &r.lowered) {
                (Ok(f), Ok(p)) if crate::steps::agree(p, f) => {
                    let edges = p
                        .normal
                        .entries()
                        .map(|(_, v)| v.to_vec())
                        .collect::<Vec<_>>();
                    assert_eq!(edges.len(), 2);
                    assert_eq!(edges[0], [Some(1)]);
                    assert_eq!(edges[1].last(), Some(&None));
                    assert!(edges[1][..edges[1].len() - 1].iter().all(|v| *v == Some(1)));
                }
                (a, b) => absent.push((
                    &r.name,
                    a.as_ref().err().map(|e| &e.reason),
                    b.as_ref().err().map(|e| &e.reason),
                )),
            }
        }
        assert!(absent.is_empty(), "{absent:?}");
    });
}

#[test]
fn never_storage_requires_a_marker_at_the_right_origin() {
    with_compiler("87/plain_loop", |tcx, mut file| {
        let rows = records(tcx, &mut file);
        for name in [
            "empty_loop",
            "with_a_semicolon",
            "no_result",
            "never_returns",
        ] {
            let r = rows.iter().find(|r| r.name == name).unwrap();
            let p = r.lowered.as_ref().ok().unwrap().iteration.as_ref().unwrap();
            let body = &get_body_with_borrowck_facts(tcx, r.def).body;
            let check = |b| graph(tcx, &file, b, p.syntax.clone(), p.context);
            assert!(check(body).unwrap() == **p);
            if name == "never_returns" {
                assert!(p.storage.is_none() && body.return_ty().is_never());
                continue;
            }
            let (at, l) = p.storage.unwrap();
            let mut changed = body.clone();
            changed.basic_blocks.as_mut()[at.block].statements[at.statement_index].kind = S::Nop;
            assert!(check(&changed).is_err());
            let mut changed = body.clone();
            changed.local_decls[l].source_info.span = body.span;
            assert!(check(&changed).is_err());
            let mut changed = body.clone();
            changed.local_decls[l].mutability = changed.local_decls[l].mutability.invert();
            assert!(check(&changed).is_err());
            let mut changed = body.clone();
            let duplicate = changed.basic_blocks[at.block].statements[at.statement_index].clone();
            changed.basic_blocks.as_mut()[at.block]
                .statements
                .push(duplicate);
            assert!(check(&changed).is_err());
        }
    });
}
