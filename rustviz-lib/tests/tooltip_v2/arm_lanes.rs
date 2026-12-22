//! Every arm that goes on must be drawn to where the arms meet.
//! `else if` nests a conditional inside the last arm of another. The
//! nested one has a join of its own, linked to the outer join.
use super::*;
use roxmltree::Node;

fn num(n: Node<'_, '_>, key: &str) -> f64 {
    n.attribute(key).unwrap().parse().unwrap()
}

fn dot<'a, 'input>(d: &'a Document<'input>, id: &str) -> Node<'a, 'input> {
    d.descendants()
        .find(|n| n.attribute("data-rv-id") == Some(id))
        .unwrap_or_else(|| {
            let ids: Vec<_> = d
                .descendants()
                .filter(|n| n.attribute("data-rv-kind") == Some("dot"))
                .filter_map(|n| n.attribute("data-rv-id"))
                .collect();
            panic!("missing {id} among {ids:?}")
        })
}

pub(super) fn centre(d: &Document<'_>, id: &str) -> (f64, f64) {
    let circle = dot(d, id)
        .descendants()
        .find(|n| n.has_tag_name("circle"))
        .unwrap();
    (num(circle, "cx"), num(circle, "cy"))
}

fn has_dot(d: &Document<'_>, id: &str) -> bool {
    d.descendants().any(|n| n.attribute("data-rv-id") == Some(id))
}

/// Whether the column's own ink leads down from one dot to the other.
pub(super) fn leads(d: &Document<'_>, from: &str, to: &str) -> bool {
    let hash = dot(d, from).attribute("data-hash");
    assert_eq!(hash, dot(d, to).attribute("data-hash"), "{from} {to}");
    let strokes: Vec<_> = d
        .descendants()
        .filter(|n| {
            n.has_tag_name("line") && n.has_attribute("x1") && n.attribute("data-hash") == hash
        })
        .map(|n| {
            let a = (num(n, "x1"), num(n, "y1"));
            let b = (num(n, "x2"), num(n, "y2"));
            if a.1 <= b.1 { (a, b) } else { (b, a) }
        })
        .collect();
    // (A short line ends on the rim of its dot, 5 from the centre.)
    let to = centre(d, to);
    let mut work = vec![centre(d, from)];
    let mut seen = vec![false; strokes.len()];
    while let Some(p) = work.pop() {
        if (p.0 - to.0).hypot(p.1 - to.1) < 6.0 {
            return true;
        }
        for (i, &(a, b)) in strokes.iter().enumerate() {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let t = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-9);
            let t = t.clamp(0.0, 1.0);
            let near = (a.0 + t * dx - p.0).hypot(a.1 + t * dy - p.1) < 3.0;
            if near && !seen[i] {
                seen[i] = true;
                work.push(b);
                // An exit's spur leaves the line part of the way down.
                work.extend(strokes.iter().map(|s| s.0).filter(|q| {
                    let t = (((q.0 - a.0) * dx + (q.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
                    q.1 >= p.1 && (a.0 + t * dx - q.0).hypot(a.1 + t * dy - q.1) < 3.0
                }));
            }
        }
    }
    false
}

pub(super) fn inspect(name: &str, source: &str, check: impl FnOnce(&Document<'_>)) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), name, source, true);
    let doc = Document::parse(&svg).unwrap();
    check(&doc);
    let records = audit["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
}

/// Each arm's value is received on its own row, and leads to the join.
fn all_meet(d: &Document<'_>, arms: &[&str], join: &str) {
    for arm in arms {
        assert!(leads(d, arm, join), "{arm} doesn't reach {join}");
    }
}

// The compiler ends the storage of the inner condition on the closing brace,
// which is written inside the outer `else`. The arms have met by then.
#[test]
fn else_if_calls_reach_the_join() {
    inspect("else_if_calls_reach_the_join", r#"fn main() {
    let a = 3;
    let chosen = if a == 1 {
        String::from("one")
    } else if a == 2 {
        String::from("two")
    } else {
        String::from("many")
    };
    println!("{chosen}");
}
"#, |d| {
        all_meet(d, &["chosen@L4:dot:staged_init", "chosen@L6:dot:staged_init", "chosen@L8:dot:staged_init"], "chosen@L9:dot:acquire+branch_join");
    });
}

#[test]
fn else_if_move_and_calls_reach_the_join() {
    inspect("else_if_move_and_calls_reach_the_join", r#"fn main() {
    let a = 3;
    let name = String::from("x");
    let chosen = if a == 1 {
        name
    } else if a == 2 {
        String::from("two")
    } else {
        String::from("many")
    };
    println!("{chosen}");
}
"#, |d| {
        all_meet(d, &["chosen@L5:dot:staged_init", "chosen@L7:dot:staged_init", "chosen@L9:dot:staged_init"], "chosen@L10:dot:acquire+branch_join");
    });
}

#[test]
fn else_if_two_moves_and_a_call_reach_the_join() {
    inspect("else_if_two_moves_and_a_call_reach_the_join", r#"fn main() {
    let a = 3;
    let x = String::from("x");
    let y = String::from("y");
    let chosen = if a == 1 {
        x
    } else if a == 2 {
        y
    } else {
        String::from("many")
    };
    println!("{chosen}");
}
"#, |d| {
        all_meet(d, &["chosen@L6:dot:staged_init", "chosen@L8:dot:staged_init", "chosen@L10:dot:staged_init"], "chosen@L11:dot:acquire+branch_join");
    });
}

#[test]
fn else_if_after_if_let_reaches_the_join() {
    inspect("else_if_after_if_let_reaches_the_join", r#"fn main() {
    let word: Option<String> = Some(String::from("hi"));
    let n = 3;
    let chosen = if let Some(w) = word {
        w
    } else if n > 2 {
        String::from("big")
    } else {
        String::from("small")
    };
    println!("{chosen}");
}
"#, |d| {
        all_meet(d, &["chosen@L5:dot:staged_init", "chosen@L7:dot:staged_init", "chosen@L9:dot:staged_init"], "chosen@L10:dot:acquire+branch_join");
    });
}

// A middle join of a longer chain acquires nothing. It has its mark alone.
#[test]
fn else_if_five_arms_reach_the_join() {
    inspect("else_if_five_arms_reach_the_join", r#"fn main() {
    let a: i32 = 3;
    let price = if a == 1 {
        a.pow(2)
    } else if a == 2 {
        a.pow(3)
    } else if a == 3 {
        a.pow(4)
    } else if a == 4 {
        a.pow(5)
    } else {
        a.pow(6)
    };
    println!("{price}");
}
"#, |d| {
        all_meet(d, &["price@L4:dot:staged_init", "price@L6:dot:staged_init", "price@L8:dot:staged_init", "price@L10:dot:staged_init", "price@L12:dot:staged_init"], "price@L13:dot:acquire+branch_join");
    });
}

#[test]
fn else_if_four_moves_reach_the_join() {
    inspect("else_if_four_moves_reach_the_join", r#"fn main() {
    let a = 3;
    let w = String::from("w");
    let x = String::from("x");
    let y = String::from("y");
    let z = String::from("z");
    let chosen = if a == 1 {
        w
    } else if a == 2 {
        x
    } else if a == 3 {
        y
    } else {
        z
    };
    println!("{chosen}");
}
"#, |d| {
        all_meet(d, &["chosen@L8:dot:staged_init", "chosen@L10:dot:staged_init", "chosen@L12:dot:staged_init", "chosen@L14:dot:staged_init"], "chosen@L15:dot:acquire+branch_join");
    });
}

#[test]
fn else_if_deferred_let_reaches_the_join() {
    inspect("else_if_deferred_let_reaches_the_join", r#"fn main() {
    let a = 3;
    let chosen;
    if a == 1 {
        chosen = String::from("one");
    } else if a == 2 {
        chosen = String::from("two");
    } else {
        chosen = String::from("many");
    }
    println!("{chosen}");
}
"#, |d| {
        all_meet(d, &["chosen@L5:dot:acquire", "chosen@L7:dot:acquire", "chosen@L9:dot:acquire"], "chosen@L10:dot:branch_join");
    });
}

// Control: these arms have been joined all along.
#[test]
fn else_if_three_moves_reach_the_join() {
    inspect("else_if_three_moves_reach_the_join", r#"fn main() {
    let a = 3;
    let x = String::from("x");
    let y = String::from("y");
    let z = String::from("z");
    let chosen = if a == 1 {
        x
    } else if a == 2 {
        y
    } else {
        z
    };
    println!("{chosen}");
}
"#, |d| {
        all_meet(d, &["chosen@L7:dot:staged_init", "chosen@L9:dot:staged_init", "chosen@L11:dot:staged_init"], "chosen@L12:dot:acquire+branch_join");
    });
}

// The `break` in the middle leaves the loop. The arms on either side of it
// meet, even though the body has no code after them.
#[test]
fn match_arms_around_a_break_meet() {
    inspect("match_arms_around_a_break_meet", r#"fn match_arm(mut v: Vec<String>, tags: &[u8]) {
    for t in tags {
        match t {
            0 => v.push(String::from("zero")),
            1 => {
                v.clear();
                break;
            }
            _ => v.push(String::from("more")),
        }
    }
    drop(v);
}
"#, |d| {
        all_meet(d, &["v@L4:dot:mutable_lend+mutable_reacquire", "v@L9:dot:mutable_lend+mutable_reacquire"], "v@L10:dot:branch_join");
        assert!(!leads(d, "v@L6:dot:mutable_lend+mutable_reacquire", "v@L10:dot:branch_join"));
        assert!(!has_dot(d, "v@L11:dot:loop_end"));
    });
}

#[test]
fn match_arms_above_a_break_meet() {
    inspect("match_arms_above_a_break_meet", r#"fn main() {
    let mut v = vec![String::from("a")];
    let tags = [0, 1, 2];
    for t in tags {
        match t {
            0 => v.push(String::from("zero")),
            1 => v.push(String::from("one")),
            _ => break,
        }
    }
    drop(v);
}
"#, |d| {
        all_meet(d, &["v@L6:dot:mutable_lend+mutable_reacquire", "v@L7:dot:mutable_lend+mutable_reacquire"], "v@L9:dot:branch_join");
        assert!(!has_dot(d, "v@L10:dot:loop_end"));
    });
}

// Control: one arm goes on alone, past the arm that leaves the loop.
#[test]
fn one_arm_goes_on_beside_a_break() {
    inspect("one_arm_goes_on_beside_a_break", r#"fn main() {
    let mut v = vec![String::from("a")];
    let tags = [0, 1, 2];
    for t in tags {
        if t == 0 {
            v.push(String::from("zero"));
        } else {
            v.clear();
            break;
        }
    }
    drop(v);
}
"#, |d| {
        all_meet(d, &["v@L6:dot:mutable_lend+mutable_reacquire"], "v@L10:dot:branch_join");
        assert!(!leads(d, "v@L8:dot:mutable_lend+mutable_reacquire", "v@L10:dot:branch_join"));
    });
}

/// Each arm that goes on jumps to the head of the loop by itself. No code
/// of the body runs after the `match`, so nothing there joins them.
#[test]
fn arms_that_jump_back_one_by_one_run_to_the_loop_end() {
    inspect("arms_that_jump_back_one_by_one_run_to_the_loop_end", r#"enum Phase {
    Start(String),
    Middle(String),
    Finish(String),
}
fn drive(mut phase: Phase) -> String {
    loop {
        match phase {
            Phase::Start(s) => {
                phase = Phase::Middle(s);
            }
            Phase::Middle(s) => {
                phase = Phase::Finish(s);
            }
            Phase::Finish(s) => break s,
        }
    }
}
"#, |d| {
        for from in ["phase@L10:dot:reassign_no_drop+acquire", "phase@L13:dot:reassign_no_drop+acquire"] {
            assert!(leads(d, from, "phase@L18:dot:owner_go_out_of_scope"), "{from}");
        }
    });
}

// The borrow starts on the arm. The failed pattern ends it on the same row.
#[test]
fn an_activated_borrow_stays_on_its_arm() {
    inspect("an_activated_borrow_stays_on_its_arm", r#"fn main() {
    let mut chars = "12".chars().peekable();
    if std::env::args().count() == 1 {
        while let Some(next) = chars.peek() {
            if *next == '2' {
                break;
            }
            chars.next();
        }
    }
    println!("{:?}", chars.next());
}
"#, |d| {
        let start = dot(d, "chars@L4:dot:mutable_lend+branch");
        let text = start.attribute(replay::TEXT).unwrap();
        assert!(text.contains("directly during the borrow"), "{text}");
        let middle = centre(d, "chars@L3:dot:branch").0;
        for n in d.descendants().filter(|n| {
            n.has_tag_name("circle")
                && n.attribute("data-hash") == start.attribute("data-hash")
                && n.attribute("data-rv-line") == Some("4")
        }) {
            assert_ne!(num(n, "cx"), middle, "{:?}", n.attribute("data-rv-id"));
        }
    });
}

/// The dot where the arms meet is lower than every arm's own dot, and
/// each arm leads to it.
fn meet_below(d: &Document<'_>, arms: &[&str], join: &str) {
    for arm in arms {
        assert!(leads(d, arm, join), "{arm} doesn't reach {join}");
        let (arm_y, join_y) = (centre(d, arm).1, centre(d, join).1);
        assert!(arm_y + 20.0 < join_y, "{arm} {arm_y}, {join} {join_y}");
    }
}

// The last arm ends on line 7. The `match` ends on line 8, and the arms
// meet there, in a loop as elsewhere.
#[test]
fn arms_in_a_loop_meet_at_the_end_of_their_match() {
    inspect("arms_in_a_loop_meet_at_the_end_of_their_match", r#"fn main() {
    let names = vec![String::from("Bo"), String::from("Cy")];
    let mut best: Option<String> = None;
    for name in names {
        best = match best {
            None => Some(name),
            keep => keep,
        };
    }
    println!("{best:?}");
}
"#, |d| {
        let join = "best@L8:dot:acquire+branch_join+reassign_no_drop";
        // (The `None` arm has no dot of its own.)
        assert!(leads(d, "best@L5:dot:branch", join));
        let (moved, meet) = (centre(d, "best@L7:dot:move").1, centre(d, join).1);
        assert!(moved + 20.0 < meet, "{moved} {meet}");
        meet_below(d, &["name@L5:dot:branch"], "name@L8:dot:branch_join");
    });
}

#[test]
fn arms_around_a_break_meet_at_the_end_of_their_match() {
    inspect("arms_around_a_break_meet_at_the_end_of_their_match", r#"fn main() {
    let mut out = Vec::new();
    for n in 0..8 {
        let s = n.to_string();
        match n {
            3 => out.push(s),
            6 => break,
            _ => println!("{}", s),
        }
    }
    println!("{}", out.len());
}
"#, |d| {
        meet_below(d, &["s@L8:dot:static_lend+static_reacquire"], "s@L9:dot:branch_join");
        assert!(leads(d, "s@L9:dot:branch_join", "s@L10:dot:owner_go_out_of_scope"));
    });
}

// Control: one arm alone goes on. Its line runs to the end of the loop.
#[test]
fn one_arm_alone_runs_to_the_loop_end() {
    inspect("one_arm_alone_runs_to_the_loop_end", r#"enum List {
    Cons(String, Box<List>),
    Nil,
}

fn find_long(mut list: List) -> Option<String> {
    'search: loop {
        let sentinel = String::from("scan");
        match list {
            List::Cons(head, tail) => {
                if head.len() > 3 {
                    break 'search Some(head);
                }
                let _ = sentinel.len();
                list = *tail;
            }
            List::Nil => break 'search None,
        }
    }
}

fn main() {
    let l = List::Cons(String::from("hello"), Box::new(List::Nil));
    let _ = find_long(l);
}
"#, |d| {
        assert!(leads(d, "list@L15:dot:acquire+reassign_no_drop", "list@L20:dot:owner_go_out_of_scope"));
        assert!(leads(d, "sentinel@L14:dot:static_lend+static_reacquire", "sentinel@L19:dot:branch_join+owner_go_out_of_scope"));
    });
}
