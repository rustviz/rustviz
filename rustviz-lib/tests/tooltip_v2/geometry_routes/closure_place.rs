//! Where a closure's columns and its marks on a captured variable stand.
use super::{break_track::dots, *};

fn header(d: &Document<'_>, var: &str) -> (f64, f64) {
    let mut found = d.descendants().filter(|n| {
        n.attribute("data-rv-kind") == Some("header") && n.attribute("data-rv-var") == Some(var)
    });
    let n = found.next().unwrap();
    assert!(found.next().is_none());
    (coord(n, "x"), coord(n, "y"))
}

// The lines of the function around both closures run past their code, so no
// column of either can stand on one of the function's.
#[test]
fn closure_place_of_a_closure_in_a_closure() {
    inspect_turn(
        "nested",
        r#"use std::thread;

fn main() {
    let prices = vec![4, 8, 15];
    let total: i32 = thread::scope(|s| {
        let mut workers = Vec::new();
        for part in prices.chunks(2) {
            workers.push(s.spawn(move || part.iter().sum::<i32>()));
        }
        workers.into_iter().map(|worker| worker.join().unwrap()).sum()
    });
    println!("{total} for {}", prices.len());
}
"#,
        |d| {
            let all = ["prices", "total", "s", "workers", "part", "worker"].map(|v| header(d, v));
            assert!(all.windows(2).all(|w| w[0].0 + 10. < w[1].0 && w[0].1 == w[1].1), "{all:?}");
        },
    );
}

// The closure is written in the `if`: all it does to the note is on that
// side's lane.
#[test]
fn closure_place_of_a_captures_end() {
    inspect_turn(
        "captured",
        r#"fn main() {
    let note = String::from("milk");
    let later = true;
    if later {
        let job = || {
            let sent = note;
            println!("{sent}");
        };
        job();
    } else {
        println!("{note}");
    }
}
"#,
        |d| {
            let lane = dots(d, "note", 5)[0].0;
            assert_ne!(lane, dots(d, "note", 4)[0].0);
            for row in [6, 8] {
                let at = dots(d, "note", row);
                assert!(!at.is_empty() && at.iter().all(|p| p.0 == lane), "L{row}: {at:?}");
            }
        },
    );
    inspect_turn(
        "straight",
        r#"fn main() {
    let note = String::from("milk");
    let job = || {
        let sent = note;
        println!("{sent}");
    };
    job();
}
"#,
        |d| {
            let line = dots(d, "note", 2)[0].0;
            for row in [4, 6] {
                assert!(dots(d, "note", row).iter().all(|p| p.0 == line));
            }
        },
    );
}
