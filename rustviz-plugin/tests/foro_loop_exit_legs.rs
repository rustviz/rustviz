// forO item 1: a `for` loop whose body moves what it assigns. The loop's
// head leaves when `next()` returns `None`; when the range is empty that is
// before any pass ran, with `s` still holding "a", which the scope end then
// drops (a runtime drop flag decides). After a pass, `s` was moved by
// `drop(s)`. So after the loop `s` may have been moved, and the path that
// leaves at the head is drawn from the head to the loop's end, where the
// paths that leave meet. Checked with rustc and a `Drop`-printing type
// standing in for String: k = 0 drops "a" at the end of `whole`, k >= 1
// drops nothing there.
fn whole(k: usize) {
    let mut s = String::from("a");
    for _ in 0..k {
        s = String::from("b");
        drop(s);
    }
    println!("end");
}

struct P {
    name: String,
    n: i32,
}

fn consume(_s: String) {}

// The same with a field: k = 0 leaves p.name's "a" in p, dropped with p at
// the end of `field`; k >= 1 leaves only p.n there.
fn field(k: usize, mut p: P) {
    for _ in 0..k {
        p.name = String::from("b");
        consume(p.name);
    }
    println!("{}", p.n);
}

fn label() -> String {
    String::from("l")
}

// forO item 2: the temporary `label()` makes is dropped at the end of the
// first operand of `&&`, on both of its edges (MIR: `drop` on the true edge
// before `n > 0`, and on the false edge before the loop is left): the test
// makes and drops it on its own row, every time it runs, the last one
// included.
fn while_cond(mut n: i32) {
    while label().len() > 0 && n > 0 {
        n -= 1;
    }
}

fn main() {
    whole(0);
    whole(2);
    field(0, P { name: String::from("a"), n: 1 });
    field(1, P { name: String::from("a"), n: 1 });
    while_cond(2);
}
