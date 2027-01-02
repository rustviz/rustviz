use super::super::{prove, Machine};
use super::*;
use crate::steps::{compiler_test::with_compiler, lowered};

#[test]
fn comparison_requires_both_reference_positions() {
    with_compiler("84/checking_two_titles", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "two_labels")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut machine = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        let mut h = machine.trace().unwrap();
        let raw = machine.facts.input_facts.as_deref().unwrap();
        let good = prove(&machine, raw, &mut h).unwrap();
        let proof = &good.formatting[0];
        assert_eq!(proof.formals.len(), 2);
        for &region in &proof.formals {
            let edges: Vec<_> = raw
                .subset_base
                .iter()
                .filter(|(_, to, _)| to.as_usize() == region)
                .collect();
            assert_eq!(edges.len(), 2);
            for arc in edges {
                let mut broken = raw.clone();
                broken.subset_base.retain(|e| e != arc);
                h.shared = Shared::default();
                assert!(
                    prove(&machine, &broken, &mut h).is_err(),
                    "missing comparison input {arc:?}"
                );
            }
        }
        // Change the instruction of each transfer in turn. The
        // unlabelled reachability relation stays exactly the same.
        let wrong = raw.cfg_edge[0].0;
        assert!(!proof.transfers.is_empty());
        for link in &proof.transfers {
            for edge in link.path.windows(2) {
                let mut broken = raw.clone();
                let found = broken
                    .subset_base
                    .iter_mut()
                    .find(|(from, to, _)| [from.as_usize(), to.as_usize()] == edge)
                    .unwrap();
                assert_ne!(found.2, wrong);
                found.2 = wrong;
                h.shared = Shared::default();
                assert!(
                    prove(&machine, &broken, &mut h).is_err(),
                    "moved comparison input {link:?}"
                );
            }
        }
    })
}
