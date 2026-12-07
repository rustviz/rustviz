// vfix8: a `while true` loop's back edge runs on every pass that doesn't
// leave it; only its exit (the condition being `false`) never runs, and
// the borrow checker still checks that exit: moving `s` after the loop
// and using it again is E0382 there, unlike after a `loop`. The mark
// where the loop goes back to its start must not say its path never runs,
// and the code that never runs starts after the loop's `}`.
#![allow(while_true)]
fn take(_s: String) {}

fn while_true_return(c: bool) {
    let s = String::from("a");
    while true {
        if c {
            return;
        }
    }
    let r = &s;
    println!("{r}");
    take(s);
}

fn nested_while_true(c: bool, d: bool) {
    let s = String::from("a");
    while true {
        while true {
            if c {
                return;
            }
            if d {
                break;
            }
        }
    }
    let r = &s;
    println!("{r}");
    take(s);
}

fn while_true_reference(c: bool) {
    let s = String::from("a");
    let r = &s;
    while true {
        println!("{r}");
        if c {
            return;
        }
    }
    println!("{s}");
}

fn while_true_break(c: bool) {
    let s = String::from("a");
    while true {
        if c {
            break;
        }
    }
    take(s);
}

fn main() {
    while_true_return(true);
    nested_while_true(true, false);
    while_true_reference(true);
    while_true_break(true);
}
