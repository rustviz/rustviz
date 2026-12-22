//! Arms that leave: the arm that goes on is the line, the others don't cut
//! it, and no stretch says that a value is there on code that never has it.
use super::arm_lanes::{centre, inspect, leads};
use super::*;

/// Each stroke of a column: its rows, its state and its words.
fn strokes(d: &Document<'_>, var: &str) -> Vec<(usize, usize, String, String)> {
    d.descendants()
        .filter(|n| {
            n.attribute("data-rv-var") == Some(var)
                && matches!(n.attribute("data-rv-kind"), Some("line" | "branch_line"))
                && !n.has_attribute("data-rv-part")
        })
        .map(|n| {
            let row = |k: &str| n.attribute(k).unwrap().parse().unwrap();
            let word = |k: &str| n.attribute(k).unwrap_or_default().to_string();
            (row("data-rv-line"), row("data-rv-line-end"), word("data-rv-state"), word("data-tooltip-text"))
        })
        .collect()
}

/// The skipped rows are hollow and say so. The rows around them are not.
fn skips(d: &Document<'_>, var: &str, first: usize, last: usize, words: &str) {
    let all = strokes(d, var);
    assert!(!all.is_empty());
    let mut covered = first;
    for (a, b, state, text) in &all {
        if *a >= first && *b <= last {
            assert_eq!(state, "full_privilege_gray", "{var} L{a}-{b}: {all:?}");
            assert_eq!(text, words, "{var} L{a}-{b}");
            assert!(*a <= covered, "a gap before L{a}: {all:?}");
            covered = covered.max(*b);
        } else {
            assert_ne!(state, "full_privilege_gray", "{var} L{a}-{b}: {all:?}");
        }
    }
    assert_eq!(covered, last, "{all:?}");
}

/// Whether the column has a vertical stroke at this point.
fn inked(d: &Document<'_>, dot: &str, x: f64, y: f64) -> bool {
    let hash = d.descendants().find(|n| n.attribute("data-rv-id") == Some(dot)).unwrap().attribute("data-hash");
    d.descendants().any(|n| {
        let at = |k: &str| n.attribute(k).unwrap().parse::<f64>().unwrap();
        n.has_tag_name("line") && n.has_attribute("x1") && n.attribute("data-hash") == hash
            && (at("x1") - at("x2")).abs() < 0.5 && (at("x1") - x).abs() < 3.0
            && at("y1").min(at("y2")) < y && y < at("y1").max(at("y2"))
    })
}

#[test]
fn value_skips_an_else_that_returns() {
    inspect("value_skips_an_else_that_returns", r#"fn main() {
    let kind = "boat";
    let engine: String;
    if kind == "car" {
        engine = String::from("diesel");
    } else {
        println!("unknown");
        return;
    }
    println!("{engine}");
}
"#, |d| skips(d, "engine", 6, 9, "This path skips the else branch."));
}

#[test]
fn value_skips_an_else_that_continues() {
    inspect("value_skips_an_else_that_continues", r#"fn all(kinds: Vec<u8>) {
    for kind in kinds {
        let engine: String;
        if kind == 1 {
            engine = String::from("diesel");
        } else {
            println!("unknown");
            continue;
        }
        println!("{engine}");
    }
}
fn main() { all(vec![1]); }
"#, |d| skips(d, "engine", 6, 9, "This path skips the else branch."));
}

#[test]
fn value_skips_a_match_arm_that_returns() {
    inspect("value_skips_a_match_arm_that_returns", r#"fn pick(kind: u8) {
    let engine: String;
    match kind {
        1 => engine = String::from("diesel"),
        _ => {
            println!("unknown");
            return;
        }
    }
    println!("{engine}");
}
fn main() { pick(1); }
"#, |d| skips(d, "engine", 5, 9, "This line skips code outside the 1 arm."));
}

// Control: both arms give the value, and nothing is skipped on the line.
#[test]
fn value_of_both_arms_skips_nothing_after_the_join() {
    inspect("value_of_both_arms_skips_nothing_after_the_join", r#"fn both(kind: u8) {
    let engine: String;
    if kind == 1 {
        engine = String::from("diesel");
    } else {
        engine = String::from("legs");
    }
    println!("{engine}");
}
fn main() { both(1); }
"#, |d| {
        for arm in ["engine@L4:dot:acquire", "engine@L6:dot:acquire"] {
            assert!(leads(d, arm, "engine@L7:dot:branch_join"), "{arm} doesn't reach the join");
        }
        assert!(strokes(d, "engine").iter().all(|s| s.0 < 7 || s.2 != "full_privilege_gray"));
    });
}

// Two arms with nothing but `return` share one block on their way out. It
// isn't where the arms that go on meet.
#[test]
fn line_goes_on_past_two_arms_that_only_return() {
    inspect("line_goes_on_past_two_arms_that_only_return", r#"fn pick(kind: u8) {
    match kind {
        1 => println!("one"),
        2 => return,
        _ => return,
    }
    println!("{kind}");
}
fn main() { pick(1); }
"#, |d| {
        let (start, end) = ("kind@L1:dot:init_ref_param", "kind@L8:dot:owner_go_out_of_scope");
        assert!(leads(d, start, end), "the line stops");
        assert_eq!(centre(d, start).0, centre(d, end).0);
    });
}

#[test]
fn value_goes_on_past_two_arms_that_only_return() {
    inspect("value_goes_on_past_two_arms_that_only_return", r#"fn pick(kind: u8) {
    let engine: String;
    match kind {
        1 => engine = String::from("diesel"),
        2 => return,
        _ => return,
    }
    println!("{engine}");
}
fn main() { pick(1); }
"#, |d| {
        assert!(leads(d, "engine@L4:dot:acquire", "engine@L9:dot:owner_go_out_of_scope"), "the line stops");
        skips(d, "engine", 5, 7, "This line skips code outside the 1 arm.");
    });
}

#[test]
fn line_goes_on_past_two_arms_that_only_break() {
    inspect("line_goes_on_past_two_arms_that_only_break", r#"fn pick(kinds: Vec<u8>, s: String) {
    let mut n = 0;
    for kind in kinds {
        match kind {
            1 => n += 1,
            2 => break,
            _ => break,
        }
        println!("{s} {n} {kind}");
    }
    println!("{s}");
}
fn main() { pick(vec![1], String::new()); }
"#, |d| {
        let (start, end) = ("kind@L3:dot:acquire", "kind@L10:dot:owner_go_out_of_scope");
        assert!(leads(d, start, end), "the line stops");
        for exit in ["kind@L6:dot:exit_path_scope_end", "kind@L7:dot:exit_path_scope_end"] {
            assert!(leads(d, start, exit), "{exit} hangs loose");
            assert!(!leads(d, exit, end), "the line goes on through {exit}");
            assert_ne!(centre(d, exit).0, centre(d, start).0);
        }
    });
}

// Given its value right before `break`, a variable has it only on that way.
// The rest of the loop's body never sees it.
#[test]
fn value_before_a_break_goes_round_the_rest_of_the_body() {
    inspect("value_before_a_break_goes_round_the_rest_of_the_body", r#"fn guess(words: Vec<String>) -> String {
    let winner;
    let mut it = words.into_iter();
    loop {
        let guess = it.next().unwrap();
        if guess == "dog" {
            winner = guess;
            break;
        }
        println!("no");
        println!("next");
    }
    winner
}
fn main() { guess(vec![String::from("dog")]); }
"#, |d| {
        let (left, met) = ("winner@L8:dot:break_jump", "winner@L12:dot:loop_exit_kept");
        assert!(leads(d, left, met), "the way out doesn't arrive");
        let ((x, a), (_, b)) = (centre(d, left), centre(d, met));
        assert!(!inked(d, left, x, (a + b) / 2.0), "winner owns a value on L10 and L11");
    });
}

// Controls: with `return`, or `continue` of an outer loop, the value ends there.
#[test]
fn value_before_a_return_ends_there() {
    inspect("value_before_a_return_ends_there", r#"fn guess(words: Vec<String>) -> usize {
    let winner: String;
    for guess in words {
        if guess == "dog" {
            winner = guess;
            println!("{}", winner);
            return winner.len();
        }
        println!("no");
        println!("next");
    }
    0
}
fn main() { guess(vec![String::from("dog")]); }
"#, |d| assert!(strokes(d, "winner").iter().all(|s| s.1 <= 7), "{:?}", strokes(d, "winner")));
}

#[test]
fn value_before_an_outer_continue_ends_there() {
    inspect("value_before_an_outer_continue_ends_there", r#"fn guess(rows: Vec<Vec<String>>) -> usize {
    let mut n = 0;
    'outer: for row in rows {
        let winner: String;
        for guess in row {
            if guess == "dog" {
                winner = guess;
                n += winner.len();
                continue 'outer;
            }
            println!("no");
            println!("next");
        }
        n += 1;
    }
    n
}
fn main() { guess(vec![vec![String::from("dog")]]); }
"#, |d| assert!(strokes(d, "winner").iter().all(|s| s.1 <= 9), "{:?}", strokes(d, "winner")));
}

// A pass that takes neither `break` goes round with the value.
#[test]
fn pass_past_two_breaks_reaches_the_brace() {
    inspect("pass_past_two_breaks_reaches_the_brace", r#"fn main() {
    let mut s = String::from("abc");
    let mut n = 0;
    let r = loop {
        n += 1;
        if n > 3 {
            break None;
        }
        if s.len() > 2 {
            break Some(s.as_mut_str());
        }
    };
    println!("{n}");
    if let Some(p) = r {
        p.make_ascii_uppercase();
    }
    println!("{s}");
}
"#, |d| {
        assert!(leads(d, "s@L11:dot:branch_join", "s@L12:dot:loop_exit_kept"), "the line stops at L11");
    });
}

// The value has gone with the `break`. What is left has a line after the
// block, and this way is the one that leads to it.
#[test]
fn moved_value_leads_out_of_its_block() {
    inspect("moved_value_leads_out_of_its_block", r#"fn unwrap_label(opt: Option<String>) -> String {
    'blk: {
        if let Some(s) = opt {
            break 'blk s;
        }
        panic!("missing");
    }
}
"#, |d| {
        assert!(leads(d, "opt@L4:dot:break_jump", "opt@L8:dot:owner_go_out_of_scope"), "the line after the block starts from nowhere");
        assert!(!leads(d, "opt@L6:dot:owner_go_out_of_scope", "opt@L8:dot:owner_go_out_of_scope"), "the panic goes on");
    });
}

#[test]
fn values_a_return_may_have_taken_lead_to_their_drop() {
    inspect("values_a_return_may_have_taken_lead_to_their_drop", r#"fn f(b: bool) -> String {
    let s = String::from("s");
    let t = String::from("t");
    return if b { s } else { t };
}
"#, |d| {
        for var in ["s", "t"] {
            let last = strokes(d, var).into_iter().max_by_key(|s| s.1).unwrap();
            assert_eq!((last.0, last.1, last.2.as_str()), (4, 5, "full_privilege_uninit"), "{var}");
        }
        // Control: nothing of the copied condition is left to drop.
        assert!(strokes(d, "b").iter().all(|s| s.1 <= 4));
    });
}

#[test]
fn arm_that_only_continues_reaches_the_end_of_its_loop() {
    inspect("arm_that_only_continues_reaches_the_end_of_its_loop", r#"fn f(c: bool) {
    let s = String::from("a");
    for _ in 0..3 {
        if c {
            continue;
        }
        drop(s);
        break;
    }
}
"#, |d| {
        assert!(leads(d, "s@L4:dot:branch", "s@L5:dot:break_jump"), "no line to the continue");
        assert!(leads(d, "s@L5:dot:break_jump", "s@L9:dot:branch_join"), "the lane stops at the continue");
    });
}

/// How many strokes of the column leave this dot's row to one side.
fn slants(d: &Document<'_>, dot: &str) -> usize {
    let hash = d.descendants().find(|n| n.attribute("data-rv-id") == Some(dot)).unwrap().attribute("data-hash");
    let (x, y) = centre(d, dot);
    let mut seen = std::collections::BTreeSet::new();
    for n in d.descendants().filter(|n| n.has_tag_name("line") && n.has_attribute("x1") && n.attribute("data-hash") == hash) {
        let at = |k: &str| n.attribute(k).unwrap().parse::<f64>().unwrap();
        if (at("x1") - x).abs() < 4.0 && at("x2") < x - 10.0 && (at("y1") - y).abs() < 22.0 {
            seen.insert(((at("y1") - y) / 8.0).round() as i64);
        }
    }
    seen.len()
}

#[test]
fn two_tests_on_one_row_enter_their_arm_once() {
    inspect("two_tests_on_one_row_enter_their_arm_once", r#"fn main() {
    let c = false;
    let s = String::from("s");
    let r = &s;
    if c || r.len() > 1 {
        println!("yes");
    }
}
"#, |d| {
        assert_eq!(slants(d, "s@L5:dot:static_reacquire+branch"), 1);
    });
}

#[test]
fn two_patterns_on_one_row_enter_their_arm_once() {
    inspect("two_patterns_on_one_row_enter_their_arm_once", r#"fn main() {
    let s = String::from("s");
    match s.as_str() {
        "hi" | "ab" => println!("1"),
        _ => println!("2"),
    }
}
"#, |d| {
        assert_eq!(slants(d, "s@L4:dot:static_reacquire+branch"), 1);
    });
}

// Each way that still needs the reference leaves from the dot where the
// other one is done with it.
#[test]
fn ways_around_a_last_use_start_at_its_dot() {
    inspect("ways_around_a_last_use_start_at_its_dot", r#"fn read(_: &String) {}
fn run(m: &mut String, a: bool, b: bool) {
    let r = &*m;
    if a {
        m.push('x');
    } else if b {
        m.push('y');
    } else {
        read(r);
    }
}
"#, |d| {
        for dot in ["r@L4:dot:static_die", "r@L6:dot:static_die"] {
            let (x, y) = centre(d, dot);
            let hash = d.descendants().find(|n| n.attribute("data-rv-id") == Some(dot)).unwrap().attribute("data-hash");
            assert!(d.descendants().any(|n| n.has_tag_name("line") && n.has_attribute("x1") && n.attribute("data-hash") == hash && {
                let at = |k: &str| n.attribute(k).unwrap().parse::<f64>().unwrap();
                (at("x1") - x).hypot(at("y1") - y) < 3.0 && at("x2") < x - 5.0 && at("y2") > y
            }), "nothing leaves {dot}");
        }
    });
}
