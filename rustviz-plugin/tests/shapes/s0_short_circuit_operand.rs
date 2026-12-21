// shape: short-circuit: a move in the right operand of && outside any if: a let and a return value.
// Found by S0 (written for vfix5's class); class vfix5.
fn consume(s: String) -> bool {
    s.len() > 1
}

fn check(c: bool, s: String) -> bool {
    c && consume(s)
}

fn main() {
    let c = std::env::args().count() > 5;
    let s = String::from("hi");
    let ok = c && consume(s);
    let t = String::from("yo");
    println!("{} {}", ok, check(true, t));
}
