//! Panic cleanup is drawn at the diverging call. A function returning
//! never can instead stop the process or loop without unwinding.
use super::*;

fn end(d: &Document<'_>, label: &str, row: &str) -> bool {
    let mut ends = d.descendants().filter(|n| {
        n.attribute("data-rv-label")
            .or_else(|| n.attribute("data-rv-var"))
            == Some(label)
            && n.attribute("data-rv-line") == Some(row)
            && n.attribute("data-rv-event") == Some("owner_go_out_of_scope")
    });
    let n = ends
        .next()
        .unwrap_or_else(|| panic!("no end for {label} at {row}"));
    assert!(ends.next().is_none());
    assert!(n.attribute("data-tooltip-text").is_none_or(str::is_empty));
    n.descendants().any(|c| {
        c.has_tag_name("polygon")
            && c.attribute("style")
                .is_some_and(|s| s.contains("--rv-drop-notch"))
    })
}

#[test]
fn panic_helper_keeps_the_owned_string_on_unwind() {
    inspect_turn(
        "panic_helper_keeps_the_owned_string_on_unwind",
        r#"// vfix7: code that never runs because a condition is always `false` is
// still borrow-checked (rustc rejects a use after a move there, E0382),
// but code after a diverging expression (`return`, `break`, `continue`,
// `panic!`, `process::exit`, `loop {}`, a `-> !` call) is unreachable:
// rustc drops it from MIR before borrow checking. Each function below has
// such unreachable code inside an `if false` block, and still uses `s`
// after the block. It compiles, which shows the borrow checker never saw
// the move into `take`. The note on the dead block must not say the
// borrow checker checks all of it.
#![allow(unreachable_code)]
fn take(_s: String) {}
fn stop() -> ! {
    panic!("stop")
}

fn after_return(c: bool) {
    let s = String::from("a");
    if false {
        let r = &s;
        if c {
            return;
            take(s);
        }
        println!("{r}");
    }
    println!("{s}");
}

fn after_break() {
    let s = String::from("a");
    if false {
        loop {
            let r = &s;
            break;
            take(s);
        }
        println!("{s}");
    }
    println!("{s}");
}

fn after_labeled_break() {
    let s = String::from("a");
    if false {
        'a: {
            let r = &s;
            break 'a;
            take(s);
        }
        println!("{s}");
    }
    println!("{s}");
}

fn after_continue(v: Vec<bool>) {
    let s = String::from("a");
    if false {
        for x in v {
            if x {
                continue;
                take(s);
            }
            println!("{x}");
        }
        println!("{s}");
    }
    println!("{s}");
}

fn after_panic(c: bool) {
    let s = String::from("a");
    if false {
        let r = &s;
        if c {
            panic!("stop");
            take(s);
        }
        println!("{r}");
    }
    println!("{s}");
}

fn after_exit(c: bool) {
    let s = String::from("a");
    if false {
        let r = &s;
        if c {
            std::process::exit(1);
            take(s);
        }
        println!("{r}");
    }
    println!("{s}");
}

fn after_endless_loop(c: bool) {
    let s = String::from("a");
    if false {
        let r = &s;
        if c {
            loop {}
            take(s);
        }
        println!("{r}");
    }
    println!("{s}");
}

fn after_never_call(c: bool) {
    let s = String::from("a");
    if false {
        let r = &s;
        if c {
            stop();
            take(s);
        }
        println!("{r}");
    }
    println!("{s}");
}

fn main() {
    after_return(false);
    after_break();
    after_labeled_break();
    after_continue(vec![true]);
    after_panic(false);
    after_exit(false);
    after_endless_loop(false);
    after_never_call(false);
}
"#,
        |d| {
            assert!(end(d, "s", "114"), "cleanup of the String in the stop arm");
        },
    );
}

#[test]
fn only_notch_a_proved_unwind() {
    inspect_turn(
        "only_notch_a_proved_unwind",
        r#"fn spinning() -> ! { loop {} }
fn done() -> ! { std::process::exit(0) }
fn stop() -> ! { panic!("stop") }
fn example(a:bool,b:bool,c:bool){
    let s = String::from("abc");
    if a {
        spinning();
    }
    if b {
        done();
    }
    if c {
        stop();
    }
    drop(s);
}
"#,
        |d| {
            assert!(end(d, "s", "13"), "cleanup of the owned String");
            assert!(!end(d, "s", "7"));
            assert!(!end(d, "s", "10"));
        },
    );
}

#[test]
fn direct_panic_in_a_loop_method_and_argument() {
    inspect_turn(
        "panic_sites_in_loops_and_arms",
        r#"// #1553: a call to a function of the user's that returns `!`. One whose
// body always panics (`fail`) unwinds, dropping what is in scope, as a
// `panic!()` there would; one that always ends the process (`quit`) or
// loops forever (`spin`) drops nothing; for one whose body doesn't say
// (`maybe`: it panics or loops), the tooltip says what happens either way.
// main drew none of these calls as leaving.
fn fail() -> ! {
    panic!("x")
}

fn main() {
    let s = String::from("hey");
    loop {
        fail();
    }
}

fn in_branch() {
    let s1 = String::from("hey");
    if s1.len() > 1 {
        fail();
    }
    println!("{}", s1);
}

fn quit(code: i32) -> ! {
    eprintln!("bye");
    std::process::exit(code)
}

fn exits() {
    let s2 = String::from("hey");
    if s2.len() > 1 {
        quit(1);
    }
    println!("{}", s2);
}

fn spin() -> ! {
    loop {}
}

fn spins() {
    let s3 = String::from("hey");
    if s3.len() > 1 {
        spin();
    }
    println!("{}", s3);
}

fn maybe(n: u32) -> ! {
    if n > 3 { panic!("big") } else { loop {} }
}

fn unknown() {
    let s4 = String::from("hey");
    maybe(2);
}

struct App;

impl App {
    fn die(&self) -> ! {
        unreachable!("done")
    }
}

fn method() {
    let app = App;
    let s5 = String::from("hey");
    match s5.len() {
        0 => app.die(),
        _ => println!("{}", s5),
    }
}

// Sibling contexts: a let-else's `else`, a branch of a `let`'s value, a
// call's argument.
fn let_else(o: Option<u32>) {
    let s6 = String::from("hey");
    let Some(n) = o else { fail() };
    println!("{} {}", s6, n);
}

fn let_value() {
    let s7 = String::from("hey");
    let n: u32 = if s7.is_empty() { spin() } else { 3 };
    println!("{} {}", s7, n);
}

fn argument() {
    let s8 = String::from("hey");
    if s8.len() > 9 {
        drop(fail());
    }
    println!("{}", s8);
}
"#,
        |d| {
            for (label, row) in [("s", "14"), ("s1", "21"), ("s5", "72"), ("s8", "94")] {
                assert!(end(d, label, row), "missing cleanup on {label} at {row}");
            }
            for (label, row) in [("s2", "34"), ("s3", "46"), ("s4", "57")] {
                assert!(!end(d, label, row), "not a definite panic at {row}");
            }
        },
    );
}
