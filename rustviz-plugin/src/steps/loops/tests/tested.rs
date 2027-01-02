//! A tested value with an end at a jump and another at the brace.
use super::*;
use crate::steps::history::{Cause, History};

const END: &str = "The temporary holding the result of find is dropped here.";

#[test]
fn an_early_end_belongs_to_its_jump() {
    with_compiler("125/leaving_a_test", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let render = || page::render(&file, &records);
        let good = render();
        assert!(good.inventory.iter().all(|e| e.drawn));
        audit::publish(tcx, &file, &records, render()).unwrap();
        let doc = Document::parse(&good.timeline_panel).unwrap();
        // The break of leave_a_match, then the brace of its match.
        let ends: Vec<_> = doc
            .descendants()
            .filter(|e| {
                e.attribute("data-rv-kind") == Some("dot")
                    && e.attribute("data-tooltip-text") == Some(END)
            })
            .take(2)
            .collect();
        let rows: Vec<_> = ends
            .iter()
            .map(|e| e.attribute("data-rv-line").unwrap())
            .collect();
        assert_eq!(rows, ["10", "13"]);
        let details = |k: usize| ends[k].attribute("data-rv-details").unwrap();
        assert_ne!(details(0), details(1));
        for (k, edit) in [
            (0, "remove"),
            (1, "remove"),
            (0, "date"),
            (0, "words"),
            (1, "words"),
        ] {
            let at = ends[k].range();
            let text = &good.timeline_panel[at.clone()];
            let changed = match edit {
                "remove" => String::new(),
                "date" => text.replace("data-rv-line=\"10\"", "data-rv-line=\"13\""),
                _ => {
                    let raw = |k: usize| {
                        &good.timeline_panel[ends[k]
                            .attribute_node("data-rv-details")
                            .unwrap()
                            .range_value()]
                    };
                    text.replace(raw(k), raw(1 - k))
                }
            };
            assert_ne!(changed, text, "{edit}");
            let mut p = render();
            p.timeline_panel.replace_range(at, &changed);
            Document::parse(&p.timeline_panel).unwrap();
            audit::publish(tcx, &file, &records, p)
                .map(|_| ())
                .expect_err(edit);
        }
    });
}

// Damage the proposal and the observation alike, so that they agree
// with each other. The page check still has the source and rustc.
#[test]
fn both_sides_cannot_move_an_early_end_to_the_brace() {
    let drop = |h: &History| {
        let d = h.piece.as_ref()?.departure?;
        (d.first..d.end).find(|&k| {
            matches!(
                h.events[k].action,
                Action::Drop {
                    cause: Cause::Test { .. },
                    ..
                }
            )
        })
    };
    let edits: [(&str, fn(&mut History, usize)); 3] = [
        ("row", |h, k| {
            let Action::Drop {
                cause: Cause::Test { completed, .. },
                ..
            } = h.events[k].action
            else {
                unreachable!()
            };
            h.events[k].row = completed.last;
        }),
        ("end", |h, _| {
            h.piece.as_mut().unwrap().departure.as_mut().unwrap().end -= 1;
        }),
        ("order", |h, k| h.events.swap(k, k - 1)),
    ];
    for (what, edit) in edits {
        with_compiler("125/leaving_a_test", move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let good = page::render(&file, &records);
            let mut other = read(tcx, &mut file);
            evidence(tcx, &file, &mut other, Trace::Page);
            let mut changed = 0;
            let r = other
                .iter_mut()
                .find(|r| r.name == "two_open_results")
                .unwrap();
            let all = r.values.as_mut().unwrap().as_mut().unwrap().values_mut();
            let seen = r.proof.as_mut().unwrap().as_mut().unwrap().values_mut();
            for (a, b) in all.zip(seen.map(|p| &mut p.observed)) {
                let Some(k) = drop(a) else { continue };
                assert_eq!(drop(b), Some(k));
                edit(a, k);
                edit(b, k);
                changed += 1;
            }
            assert!(changed > 0);
            audit::publish(tcx, &file, &other, good)
                .map(|_| ())
                .expect_err(what);
            // Nor does a page drawn from the same mistake pass.
            if let Ok(drawn) = page::offer(&file, &other, &Default::default()) {
                audit::publish(tcx, &file, &other, drawn)
                    .map(|_| ())
                    .expect_err(what);
            }
        });
    }
}
