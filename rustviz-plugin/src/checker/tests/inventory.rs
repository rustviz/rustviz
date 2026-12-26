use super::*;
use StepId::*;

#[path = "inventory/oracle.rs"]
mod oracle;

fn tables(f: impl Fn(&Table, &Body<'_>) + Send) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../core.artifacts/step-inventory/controls/steps.rs");
    crate::body_failure_tests::with_tcx_as(path, "lib", move |tcx| {
        let ids = inventory::owners(tcx);
        assert!(!ids.is_empty());
        for d in ids {
            let table = read(tcx, d);
            f(&table, &session::facts(tcx, d).body);
        }
    });
}

#[test]
fn each_step_is_required_exactly_once() {
    tables(|t, _| {
        let steps = t.inventory();
        let mut actual: Vec<_> = steps.iter().collect();
        actual.reverse();
        assert_eq!(steps.check(actual.iter().copied()), Ok(()));
        for i in 0..actual.len() {
            let id = actual[i];
            let missing = actual[..i].iter().chain(&actual[i + 1..]).copied();
            assert_eq!(steps.check(missing), Err(Mismatch::Missing(id)));
            let twice = actual.iter().copied().chain([id]);
            assert_eq!(steps.check(twice), Err(Mismatch::Doubled(id)));
            if i > 0 {
                let mut same_size = actual.clone();
                same_size[i] = actual[i - 1];
                assert_eq!(steps.check(same_size), Err(Mismatch::Doubled(actual[i - 1])));
            }
        }
        let extra = Entry(t.vars.len());
        assert_eq!(steps.check(actual.into_iter().chain([extra])), Err(Mismatch::Unexpected(extra)));
    });
}

#[test]
fn raw_inputs_storage_and_entrances_have_distinct_identities() {
    tables(|t, b| {
        let steps = t.inventory();
        let keys: BTreeSet<_> = steps.iter().collect();
        let fixed = rustc_mir_dataflow::impls::always_storage_live_locals(b);
        for arg in b.args_iter() {
            assert!(keys.contains(&Entry(arg.index())));
        }
        for (at, instruction) in t.steps.iter().enumerate() {
            for (index, u) in instruction.uses.iter().enumerate() {
                let key = Access(Input { at, index });
                assert!(keys.contains(&key));
                if u.op == Operation::Close {
                    assert!(!keys.contains(&Scope(at, u.slot)));
                    for &f in t.routes.fields(u.slot) {
                        assert!(keys.contains(&Scope(at, f)));
                        assert_eq!(steps.scope_owner(at, f), Some(key));
                    }
                }
            }
            if instruction.form == Form::Return {
                for s in fixed.iter().filter(|&s| s != mir::RETURN_PLACE) {
                    assert!(keys.contains(&Scope(at, s.index())));
                }
            }
        }
        for (&at, drop) in &t.destruction {
            assert!(keys.contains(&Drop(at)));
            let sites: Vec<_> = steps.drop_sites(at).collect();
            assert!(!sites.is_empty());
            for (i, c) in sites {
                assert_eq!(c.at, at);
                // After elaboration the owner can have a ladder of
                // instructions. Use the exact member of that ladder.
                if drop.blocks.is_empty() {
                    assert_eq!(c.instruction, drop.place);
                } else {
                    assert!(
                        drop.parts.contains_key(&c.instruction) || drop.destructors.contains_key(&c.instruction)
                    );
                }
                assert!(t.vars[drop.place].key.contains(&t.vars[c.instruction].key));
                assert!(keys.contains(&Cleanup(i)));
                assert_eq!(keys.contains(&Member(i)), c.member);
            }
        }
    });
}
