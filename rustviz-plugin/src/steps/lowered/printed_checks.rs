use super::*;
use crate::steps::{arithmetic, compiler_test::with_compiler};
use mir::{Operand as O, Rvalue as R};

#[test]
fn a_printed_constant_cannot_hide_a_read_of_the_parameter() {
    with_compiler("84/printing_constants", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "with_a_number")
            .unwrap();
        let chain = read(tcx, &file, def).map_err(|e| e.0).unwrap();
        assert_eq!(chain.formats.promotions.len(), 2);
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let normal = chain.normal.single().unwrap();
        let accepts = |body| {
            arithmetic::read(
                tcx,
                body,
                normal,
                &counts(body).1,
                &file,
                chain.formats.promotions.values(),
                &chain.normal,
                bounds::Bounds::default(),
            )
            .is_ok()
        };
        assert!(accepts(&facts.body));
        // Keep the same location and pair type. Change the actual
        // input to the duplicated overflow calculation.
        let mut body = facts.body.clone();
        let parameter = body.args_iter().next().unwrap();
        let mut changed = false;
        for data in body.basic_blocks.as_mut_preserves_cfg() {
            for stmt in &mut data.statements {
                let S::Assign(a) = &mut stmt.kind else {
                    continue;
                };
                let R::BinaryOp(mir::BinOp::AddWithOverflow, args) = &mut a.1 else {
                    continue;
                };
                if matches!(args.0, O::Constant(_)) && !changed {
                    args.0 = O::Copy(mir::Place::from(parameter));
                    changed = true;
                }
            }
        }
        assert!(changed && !accepts(&body));
    });
}
