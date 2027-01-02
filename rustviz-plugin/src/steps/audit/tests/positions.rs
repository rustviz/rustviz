//! The rendered bytes and every loan are unchanged. Only the proposed
//! association between a child and its parent has been altered.
use super::*;
use crate::steps::roles::{Edge, Role};
use rustc_hir::{ExprKind as E, HirId, StmtKind as S};
use rustc_middle::ty::TyCtxt;

fn rejects(tcx: TyCtxt<'_>, file: &File, records: &[Record], reason: &str) {
    let err = publish(tcx, file, records, page::render(file, records)).unwrap_err();
    assert!(format!("{err:#}").contains(reason), "{err:#}");
}

#[test]
fn positions_distinguish_arguments_and_arms_with_the_same_consumer() {
    with_compiler("75/common_input", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let i = records
            .iter()
            .position(|r| r.name == "print_title")
            .unwrap();
        let root = tcx.hir_body_owned_by(records[i].def).value;
        let E::Block(block, _) = root.kind else {
            panic!()
        };
        let init = |n: usize| {
            let S::Let(binding) = block.stmts[n].kind else {
                panic!()
            };
            binding.init.unwrap()
        };
        let E::If(_, yes, Some(no)) = init(0).kind else {
            panic!()
        };
        let E::Call(_, args) = init(1).kind else {
            panic!()
        };
        let first = args[0].hir_id;
        let check = |records: &mut [Record], id: HirId, wrong: Edge, reason: &str| {
            let saved = records[i].positions.edges.insert(id, wrong);
            rejects(tcx, &file, records, reason);
            records[i].positions.edges.remove(&id);
            if let Some(old) = saved {
                records[i].positions.edges.insert(id, old);
            }
        };
        let read = |id| records[i].positions.edges[&id];
        let arm = read(no.hir_id);
        let operand = read(first);
        let body = read(root.hir_id);
        assert_eq!(read(yes.hir_id).role, Role::Then);
        assert_eq!(arm.role, Role::Else);
        assert_eq!(operand.role, Role::Argument(0));
        check(&mut records, yes.hir_id, arm, "wrong expression role");
        for k in [1, usize::MAX] {
            check(
                &mut records,
                first,
                Edge {
                    role: Role::Argument(k),
                    ..operand
                },
                "wrong expression role",
            );
        }
        check(
            &mut records,
            first,
            Edge {
                parent: arm.parent,
                ..operand
            },
            "wrong expression parent",
        );
        check(&mut records, root.hir_id, operand, "wrong body root");
        check(&mut records, block.hir_id, body, "extra expression");
        records[i].positions.repeated = true;
        rejects(tcx, &file, &records, "repeated expression");
        records[i].positions.repeated = false;
        records[i].positions.edges.remove(&first).unwrap();
        rejects(tcx, &file, &records, "missing expression");
    });
}

#[test]
fn an_excluded_guard_still_has_a_position() {
    with_compiler("22/mention", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = records.iter_mut().find(|r| r.name == "guard").unwrap();
        assert!(r.decision == Decision::Outside);
        let E::Block(b, _) = tcx.hir_body_owned_by(r.def).value.kind else {
            panic!()
        };
        let E::Match(_, arms, _) = b.expr.unwrap().kind else {
            panic!()
        };
        let site = arms[0].guard.unwrap().hir_id;
        let edge = r.positions.edges.get_mut(&site).unwrap();
        assert_eq!(edge.role, Role::Guard);
        edge.role = Role::Arm;
        rejects(tcx, &file, &records, "wrong expression role");
    });
}

#[test]
fn a_test_can_turn_over_without_changing_its_operands() {
    with_compiler("80/ways", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let i = records.iter().position(|r| r.name == "turned").unwrap();
        // if !(a && (b || !c)) {}
        // Only the first ! reverses the final conditional jump.
        for (from, to, n) in [
            (Role::Inverted, Role::Negated, 1),
            (Role::Negated, Role::Inverted, 1),
            (Role::LogicalTest, Role::LogicalRight, 2),
            (Role::LogicalRight, Role::LogicalTest, 2),
            (Role::LogicalTest, Role::Left, 2),
            (Role::LogicalRight, Role::Right, 2),
        ] {
            let sites: Vec<_> = records[i]
                .positions
                .edges
                .iter()
                .filter_map(|(&id, e)| (e.role == from).then_some(id))
                .collect();
            assert_eq!(sites.len(), n);
            for id in sites {
                records[i].positions.edges.get_mut(&id).unwrap().role = to;
                rejects(tcx, &file, &records, "wrong expression role");
                records[i].positions.edges.get_mut(&id).unwrap().role = from;
            }
        }
    });
}

#[test]
fn a_receiver_and_the_two_sides_of_the_brackets_are_distinct() {
    use crate::steps::Reason;
    use Notice::*;
    for (fixture, wrong) in [
        (
            "75/before_dot",
            vec![(1, IndexedChoice), (2, FieldChoice), (3, IndexChoice)],
        ),
        (
            "75/before_brackets",
            vec![(1, IndexChoice), (2, IndexedChoice)],
        ),
        (
            "75/in_a_field",
            vec![(1, IndexedChoice), (3, ReceiverChoice)],
        ),
    ] {
        with_compiler(fixture, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            for &(i, other) in &wrong {
                let actual = records[i].obstacle.unwrap();
                records[i].obstacle.as_mut().unwrap().kind = other;
                rejects(tcx, &file, &records, "wrong obstacle");
                records[i].obstacle = Some(actual);
                let why = records[i].written.as_mut().err().unwrap();
                let reason = why.reason;
                why.reason = match reason {
                    Reason::IfWithReference => Reason::IfArgument,
                    Reason::IfArgument => Reason::IfWithReference,
                    Reason::MatchWithReference => Reason::MatchArgument,
                    // The index reader first asked for a simple place.
                    Reason::Projection => continue,
                    _ => panic!("{reason:?}"),
                };
                rejects(tcx, &file, &records, "no source witness");
                records[i].written.as_mut().err().unwrap().reason = reason;
            }
        });
    }
}

#[test]
fn assignments_with_the_same_operand_have_different_parents() {
    with_compiler("75/through_a_star", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = &mut records[1];
        let root = tcx.hir_body_owned_by(r.def).value;
        let E::Block(block, _) = root.kind else {
            panic!()
        };
        let input = |i: usize| {
            let S::Semi(expr) = block.stmts[i].kind else {
                panic!()
            };
            let E::Assign(_, value, _) = expr.kind else {
                panic!()
            };
            value.hir_id
        };
        let (first, second) = (input(1), input(2));
        let a = r.positions.edges[&first];
        let b = r.positions.edges[&second];
        assert_eq!(a.role, Role::Assigned);
        assert_eq!(b.role, a.role);
        assert_ne!(a.parent, b.parent);
        r.positions.edges.insert(second, a);
        rejects(tcx, &file, &records, "wrong expression parent");
    });
}
