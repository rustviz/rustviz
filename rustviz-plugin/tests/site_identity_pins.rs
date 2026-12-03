// Task A (geometry redesign): marks bind to their exact MIR sites,
// effects and loans (`data-rv-site`, `data-rv-effect`, `data-rv-loan`,
// `data-rv-from-site`, `data-rv-to-site`; `RV3_SINGLE=1` only). One
// function per identity the row-keyed drawing used to merge.

// Two conditionals on one source row; `s` is lent inside the second.
// (The two-controls pin is on the review's witness K113,
// `edition2024/rv3_1907_shared_row_reservation` L24, where one loan ends
// on two different controls' edges.)
fn two_controls(a: bool, b: bool) -> usize {
    let s = String::from("s");
    let n = if a { 1 } else { 2 }; let m = if b { s.len() } else { 0 };
    n + m
}

// A guard's attempt, success and failure: the guard borrows the binding,
// and the borrow ends on both of the guard's outcomes.
fn guard(opt: Option<String>) -> usize {
    match opt {
        Some(t) if t.len() > 2 => t.len(),
        _ => 0,
    }
}

// A move, then a reinitialisation with the same permission: two values
// of one place.
fn reinit() -> String {
    let mut s = String::from("a");
    let t = s;
    s = String::from("b");
    println!("{}", t);
    s
}

// One cleanup reached from two exits: `s` is dropped by the same MIR
// drop on the `return` and on the `?`.
fn two_exits(c: bool, o: Option<usize>) -> Option<usize> {
    let s = String::from("x");
    if c {
        return None;
    }
    let k = o?;
    Some(k + s.len())
}

// A reference that lives wholly within one row.
fn one_row(s: String) -> String {
    let n = (&s).len();
    println!("{}", n);
    s
}

fn main() {
    println!("{}", two_controls(true, false));
    println!("{}", guard(Some(String::from("abc"))));
    println!("{}", reinit());
    println!("{:?}", two_exits(false, Some(1)));
    println!("{}", one_row(String::from("o")));
}
