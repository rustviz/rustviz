//! Change a pair of agreeing records, and draw them again. There is
//! no honest copy of either history on hand when the gate runs.
use super::*;
use crate::steps::parts::Report;
use crate::steps::{audit::publish, compiler_test::with_compiler, evidence, page, read, Trace};
use roxmltree::Document;

fn alter_both(p: &mut Report, change: impl Fn(&mut History)) {
    let source = p.values.as_mut().unwrap().as_mut().unwrap();
    let compiler = &mut p.proof.as_mut().unwrap().as_mut().unwrap().observed;
    change(source);
    change(compiler);
    assert_eq!(source, compiler);
}

#[test]
fn a_shared_mistake_is_still_a_mistake() {
    with_compiler("60/lending", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        assert_eq!(records.len(), 4);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();

        let mut reject = |name: &str, why: &str, change: &dyn Fn(&mut Report)| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let record = records.iter_mut().find(|r| r.name == name).unwrap();
            let Lesson::Parts(report) = &mut record.lesson else {
                panic!("missing {name}")
            };
            change(report);
            let drawn = page::render(&file, &records);
            assert!(drawn.inventory.iter().all(|e| e.drawn));
            assert!(
                publish(tcx, &file, &records, drawn).is_err(),
                "published {why}"
            );
        };
        reject("read_title", "incorrect end location", &|p| {
            p.proof.as_mut().unwrap().as_mut().unwrap().issues[0].end[1] += 1;
        });
        reject(
            "read_title",
            "candidate attributed to another block",
            &|p| {
                p.proof.as_mut().unwrap().as_mut().unwrap().drops[0].candidate += 1;
            },
        );
        reject("read_title", "lost sibling without a move path", &|p| {
            p.written.product.fields.pop();
            p.lowered.as_mut().unwrap().input.product.fields.pop();
            p.proof.as_mut().unwrap().as_mut().unwrap().drops[0]
                .fields
                .pop();
            alter_both(p, |h| {
                h.owners.pop();
                h.closes.last_mut().unwrap().drops.pop();
                for gap in &mut h.gaps {
                    gap.answers.remove(2);
                }
            });
        });
        reject("read_title", "equal types with swapped names", &|p| {
            p.written.product.fields.swap(0, 1);
            p.lowered.as_mut().unwrap().input.product.fields.swap(0, 1);
        });
        reject("no_borrow", "opposite destruction order", &|p| {
            p.proof.as_mut().unwrap().as_mut().unwrap().drops[0]
                .fields
                .reverse();
            alter_both(p, |h| h.closes[0].drops.reverse());
        });
        reject("read_title", "blocked sibling replacement", &|p| {
            alter_both(p, |h| {
                h.gaps[1].answers[2].assign = false;
            })
        });
        reject(
            "read_again",
            "a later move in place of the first borrow",
            &|p| {
                alter_both(p, |h| {
                    h.gaps[0].answers[2].demand = Some(5);
                })
            },
        );
        reject("read_again", "one of two demands lost", &|p| {
            alter_both(p, |h| {
                h.gaps[2].answers[2].keepers.pop();
            })
        });
        reject("open_book", "a pattern treated as a whole read", &|p| {
            alter_both(p, |h| {
                h.gaps[0].answers[1].take = false;
            })
        });
        reject("open_book", "wrong source of the local String", &|p| {
            alter_both(p, |h| {
                h.closes[0].drops[0].field = 0;
            })
        });
        reject("open_book", "a close without its triangle", &|p| {
            alter_both(p, |h| {
                h.closes[1].drops.clear();
            })
        });
        reject("read_title", "a missing insertion site", &|p| {
            p.written.breaks.remove(1);
            p.lowered.as_mut().unwrap().input.breaks.remove(1);
            alter_both(p, |h| {
                h.gaps.remove(1);
            });
        });
    });
}

#[test]
fn read_the_printed_answer_and_the_actual_marks() {
    with_compiler("60/lending", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = page::render(&file, &records);
        assert_eq!(good.inventory.iter().filter(|e| e.drawn).count(), 4);
        publish(tcx, &file, &records, good).unwrap();
        for (before, after) in [
            ("You can’t", "You can"),
            ("[[8,15,20]]", "[[8,14,20]]"),
            ("&quot;Receipt&quot;:1", "&quot;Receipt&quot;:2"),
            ("data-rv-destruction=\"0\"", "data-rv-destruction=\"1\""),
            ("b.title is still in b.", "b.author is still in b."),
            (
                "b.title is dropped here. b.author is dropped here.",
                "b.author is dropped here. b.title is dropped here.",
            ),
            ("b.author moves into author.", "b.title moves into author."),
            (">b.author</text>", ">b.title</text>"),
            ("data-rv-parts=\"true\"", ""),
            ("data-rv-drop=\"true\"", ""),
            ("data-rv-event=\"move\"", "data-rv-event=\"copy\""),
            ("stroke-width=\"11\"", "stroke-width=\"1\""),
            ("class=\"tooltip-trigger\"", "class=\"unreachable\""),
            ("rotate(180.000)", "rotate(0.000)"),
        ] {
            let mut draft = page::render(&file, &records);
            assert!(
                draft.timeline_panel.contains(before),
                "mutation target {before}"
            );
            draft.timeline_panel = draft.timeline_panel.replace(before, after);
            Document::parse(&draft.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, draft).is_err(),
                "published {after} instead of {before}"
            );
        }
        records.remove(2);
        assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
    });
}
