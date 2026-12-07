// vfix7: code behind a condition that is always `false` never runs, but
// it is in MIR and the borrow checker checks it: moving `s` there and
// using `s` afterwards is E0382. The note keeps "the borrow checker still
// checks it". (`while false` and a `match` on a constant are the same.)
fn take(_s: String) {}

fn if_false() {
    let s = String::from("a");
    println!("{s}");
    if false {
        take(s);
    }
}

fn while_false() {
    let mut s = String::from("a");
    while false {
        let r = &mut s;
        r.push('b');
    }
    println!("{s}");
}

fn match_constant() {
    let s = String::from("a");
    println!("{s}");
    match true {
        true => {}
        false => take(s),
    }
}

fn main() {
    if_false();
    while_false();
    match_constant();
}
