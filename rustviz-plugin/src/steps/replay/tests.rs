use super::*;

// fn f(mut x: String) {
//     x;
// }
fn discarded() -> History {
    let token = Site {
        first: 2,
        last: 2,
        start: 26,
        end: 27,
    };
    let source = Place { slot: 0, token };
    History {
        events: vec![
            Event {
                row: 1,
                action: Enter { slot: 0 },
            },
            Event {
                row: 2,
                action: Read {
                    source,
                    receipt: 0,
                    mode: Mode::Move,
                },
            },
            Event {
                row: 2,
                action: Drop {
                    value: 1,
                    cause: Cause::Discard,
                },
            },
        ],
        gaps: vec![
            Gap {
                first: 2,
                last: 2,
                cut: 1,
                slots: vec![Answer {
                    state: State::Full(0),
                    read: true,
                    exclusive: true,
                    take: Some(false),
                    assign: true,
                }],
            },
            Gap {
                first: 3,
                last: 3,
                cut: 3,
                slots: vec![Answer {
                    state: State::Moved(1),
                    read: false,
                    exclusive: false,
                    take: Some(false),
                    assign: true,
                }],
            },
        ],
        exit: vec![State::Moved(1)],
    }
}

#[test]
fn the_whole_history_is_compared_including_negative_answers() {
    let observed = discarded();
    assert!(agree(&discarded(), &observed).is_ok());
    let changes: &[fn(&mut History)] = &[
        |h| h.events[1].row -= 1,
        |h| h.events[1].action = Enter { slot: 0 },
        |h| {
            h.events[2].action = Drop {
                value: 0,
                cause: Cause::Discard,
            }
        },
        |h| {
            h.events[2].action = Drop {
                value: 1,
                cause: Cause::Exit(0),
            }
        },
        |h| h.events.swap(1, 2),
        |h| {
            h.events.pop();
        },
        |h| h.gaps[0].cut += 1,
        |h| h.gaps[1].last += 1,
        |h| h.gaps[0].slots[0].take = Some(true),
        |h| h.gaps[1].slots[0].assign = false,
        |h| h.gaps[1].slots[0].read = true,
        |h| h.gaps[1].slots.clear(),
        |h| h.exit[0] = State::Empty,
    ];
    for (i, change) in changes.iter().enumerate() {
        let mut wrong = discarded();
        change(&mut wrong);
        assert!(
            matches!(agree(&wrong, &observed), Err(Error::Different { .. })),
            "change {i}"
        );
    }
}

// Exercise the actual publication gate. Calling agree() alone cannot
// detect a missing call to agree(), or missing evidence at its input.
#[test]
fn a_real_check_needs_the_proposal_and_the_elaborated_drop_order() {
    use crate::steps::{values, written};
    struct Probe(bool);
    impl rustc_driver::Callbacks for Probe {
        fn config(&mut self, cfg: &mut rustc_interface::Config) {
            cfg.override_queries = Some(rustc_utils::mir::borrowck_facts::override_queries);
        }
        fn after_analysis<'tcx>(
            &mut self,
            _: &rustc_interface::interface::Compiler,
            tcx: TyCtxt<'tcx>,
        ) -> rustc_driver::Compilation {
            let file = File::select(tcx, None).unwrap();
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == "fresh")
                .unwrap();
            let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut h = values::evaluate(&f).unwrap();
            let proof = check(tcx, &file, def, &f, &h).unwrap();
            assert_eq!(proof.drops.len(), 3);
            h.events[0].row += 1;
            assert!(matches!(
                check(tcx, &file, def, &f, &h),
                Err(Error::Different {
                    section: "events",
                    index: 0,
                    ..
                })
            ));
            h.events[0].row -= 1;
            let mut missing = Machine::load(tcx, &file, def, &f).unwrap();
            missing.retained.pop_front().unwrap();
            assert!(matches!(missing.verify(&h), Err(Error::RuntimeDrop)));
            let mut swapped = Machine::load(tcx, &file, def, &f).unwrap();
            swapped.retained.swap(0, 1);
            assert!(matches!(swapped.verify(&h), Err(Error::RuntimeDrop)));
            self.0 = true;
            rustc_driver::Compilation::Stop
        }
    }
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let root = std::process::Command::new(rustc)
        .args(["--print", "sysroot"])
        .output()
        .unwrap();
    assert!(root.status.success());
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/steps/3/replace.rs");
    let args = [
        "rustc",
        src,
        "--crate-type=lib",
        "--edition=2021",
        "-Zmir-opt-level=0",
        "-Zmaximal-hir-to-mir-coverage",
        "-Zidentify-regions",
        "--sysroot",
        std::str::from_utf8(&root.stdout).unwrap().trim(),
    ];
    let mut probe = Probe(false);
    rustc_driver::run_compiler(&args.map(str::to_owned), &mut probe);
    assert!(probe.0);
}
