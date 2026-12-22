//! A guard tests a field before the arm copies it. The failed test
//! leaves from the borrow, the copies from below it.
use super::*;

fn copies(
    d: &Document<'_>,
    name: &str,
    row: usize,
    tail: &str,
    destinations: &[&str],
    copies: usize,
    releases: usize,
) {
    let common = format!("{name}@L{row}:dot:static_lend+static_reacquire+duplicate{tail}");
    let failed = format!("{name}@L{row}:dot:static_reacquire");
    let effects = port_id(d, &common).attribute("data-rv-effect").unwrap();
    let exit = port_id(d, &failed).attribute("data-rv-effect").unwrap();
    assert_eq!(exit.matches("BorrowEnd@").count(), releases);
    assert_eq!(effects.matches("Copy@").count(), copies);
    for dest in destinations {
        let arrow = format!("{name}>{dest}@L{row}:arrow:copy");
        fork(d, &common, &failed, &arrow);
        let token = port_id(d, &arrow).attribute("data-rv-effect").unwrap();
        assert!(token.starts_with("Copy@") && effects.split_whitespace().any(|e| e == token));
    }
    let extra = format!("{name}@L{row}:dot:borrow#occ-");
    let original: Vec<_> = d
        .descendants()
        .filter(|v| {
            v.attribute("data-rv-id")
                .is_some_and(|k| k.starts_with(&extra))
        })
        .collect();
    if destinations.len() == 2 {
        let [prior] = original.as_slice() else {
            panic!("one additional borrow for the payload");
        };
        let entrance = decision_point(d, &common);
        assert_eq!(coord(*prior, "cx"), entrance.0);
        assert_eq!(coord(*prior, "cy") + 12., entrance.1);
    } else {
        assert!(original.is_empty(), "extra borrow from the same pattern");
    }
}

#[test]
fn copy_field_then_read_again() {
    inspect_turn(
        "copy_field_then_read_again",
        r#"struct Job {
    name: String,
    notes: String,
    priority: u8,
}

fn take_urgent(job: Job) -> (Option<String>, usize) {
    let taken = match job {
        Job { name, priority, .. } if priority > 5 => { let _=(&job.notes, job.priority); Some(name) },
        _ => None,
    };
    (taken, job.notes.len())
}
"#,
        |d| copies(d, "job.priority", 9, "", &["priority"], 2, 2),
    );
}

#[test]
fn copy_whole_and_payload() {
    inspect_turn(
        "copy_whole_and_payload",
        r#"fn at_bindings(o: Option<i32>) {
    if let whole @ Some(n) = o {
        println!("{:?} {}", whole, n);
    }
    match o {
        v @ Some(k) if k > 2 => println!("{:?} {}", v, k),
        _ => {}
    }
}
"#,
        |d| copies(d, "o", 6, "", &["k", "v"], 2, 2),
    );
}

#[test]
fn copy_reference_after_test_in_loop() {
    inspect_turn(
        "copy_reference_after_test_in_loop",
        r#"fn main() {
    let v = vec![String::from("a"), String::from("bb")];
    for s in &v {
        match s {
            t if t.len() > 1 => println!("long {t}"),
            t => println!("short {t}"),
        }
    }
    println!("{}", v.len());
}
"#,
        |d| {
            copies(d, "s", 5, "+hold_end", &["t"], 1, 1);
            let next = "s@L6:dot:duplicate+hold_end";
            let stop = "s@L5:dot:static_reacquire";
            let fail = decision_point(d, stop);
            let fallback = decision_point(d, next);
            assert!(reaches(d, stop, fail, fallback));
            assert!(dist(shaft(d, "s>t@L6:arrow:copy"), fallback) < 6.);
        },
    );
}
