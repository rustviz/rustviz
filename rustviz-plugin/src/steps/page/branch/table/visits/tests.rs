//! Project the table onto a visit with earlier installations.
use super::*;
use crate::steps::{compiler_test::with_compiler, read, values};

#[test]
fn a_replacement_is_due_only_on_the_row_that_makes_it() {
    with_compiler("86/build_a_pair", |tcx, mut file| {
        let records = read(tcx, &mut file);
        let r = records.iter().find(|r| r.name == "replace_a_book").unwrap();
        let f = r.written.as_ref().ok().unwrap();
        let histories = values::evaluate(f).unwrap();
        let table = Table::for_paths(&file, f, &histories).unwrap();
        let mounts: Vec<_> = table
            .rows()
            .map(|(r, _)| table.view(r.0).mounts())
            .collect();
        let mut initials = 0;
        let mut replaced = 0;
        let mut skipped = 0;
        for (row, a) in table.rows() {
            let h = a.history;
            let p = h.piece.as_ref().unwrap();
            // Delete all positions this row does not cross. There
            // must be exactly one occurrence in every other column.
            let projected = table
                .columns
                .iter()
                .enumerate()
                .filter_map(|(date, c)| {
                    let &local = c.visits.get(row)?;
                    assert_eq!(table.date(row, local).unwrap(), date);
                    Some((c.position, local))
                })
                .collect::<Vec<_>>();
            assert_eq!(projected, a.positions(&file).unwrap());
            let mut builds = 0;
            let mut drops = 0;
            for (k, e) in h.events.iter().enumerate() {
                if k < a.first {
                    assert!(table.date(row, Local::Event(k)).is_err());
                    assert!(!mounts[row.0].contains_key(&k));
                    continue;
                }
                let d = table.date(row, Local::Event(k)).unwrap();
                match e.action {
                    Action::Build { .. } => {
                        builds += 1;
                        assert!(mounts[row.0].contains_key(&k));
                        assert!(matches!(
                            table.columns[d].position.role,
                            Operation::Build(_)
                        ));
                    }
                    Action::Drop {
                        cause: history::Cause::Replace(s),
                        ..
                    } => {
                        drops += 1;
                        let Local::Event(write) = *table.columns[d].visits.get(row).unwrap() else {
                            panic!()
                        };
                        assert!(write > k);
                        assert!(
                            matches!(h.events[write].action,Action::Write{target,..} if target.slot==s)
                        );
                    }
                    _ => {}
                }
            }
            if p.from.is_none() {
                initials += 1;
                assert_eq!((builds, drops), (1, 0));
            } else if p.to.is_some() {
                replaced += 1;
                assert_eq!((builds, drops), (1, 1));
            } else {
                skipped += 1;
                assert_eq!((builds, drops), (0, 0));
            }
        }
        assert_eq!(initials, 1);
        assert!(replaced >= 2 && skipped >= 2);
    });
}
