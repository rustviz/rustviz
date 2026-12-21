// vfix6: an exit right after a `||` / `&&` whose right side moves a value
// (`return c || consume(t);`) reaches its drop of t from two MIR edges:
// the short-circuit, where t still holds its value, and the call, where t
// was moved. Only the first drops t. Each exit says which, by its test
// where the test is a plain boolean, else as one drop that runs only if
// t still holds its value. intR12 and vfix5 said "t's value is dropped
// here" unconditionally where the exit had no arm of its own. Also `&&`,
// a String, a nested chain, a value `break`, a `return` in an arm (whose
// move says both conditions) and a comparison test. `main` is the rustc
// witness: `consume` prints, then `drop t` from inside it; a `drop t`
// with no `consume` before it is the exit's own drop.
struct D(&'static str);
impl Drop for D { fn drop(&mut self) { println!("drop {}", self.0); } }
fn consume(s: D) -> bool { println!("consume({})", s.0); true }
fn take(s: String) -> bool { println!("take({s})"); true }

pub fn returned_or(c: bool) -> bool {
    let t = D("t");
    return c || consume(t);
}

pub fn returned_and(c: bool) -> bool {
    let u = D("u");
    return c && consume(u);
}

pub fn returned_string(c: bool) -> bool {
    let s = String::from("s");
    return c || take(s);
}

pub fn nested(a: bool, b: bool) -> bool {
    let n = D("n");
    return a && (b || consume(n));
}

pub fn break_value(c: bool) -> bool {
    let r = loop {
        let k = D("k");
        break c || consume(k);
    };
    r
}

pub fn in_arm(c: bool, d: bool) -> bool {
    let m = D("m");
    if d {
        return c || consume(m);
    }
    false
}

pub fn compared(x: i32) -> bool {
    let q = D("q");
    return x > 0 || consume(q);
}

fn main() {
    for c in [true, false] {
        println!("returned_or({c}) = {}", returned_or(c));
        println!("returned_and({c}) = {}", returned_and(c));
        println!("returned_string({c}) = {}", returned_string(c));
        println!("nested(true, {c}) = {}", nested(true, c));
        println!("nested(false, {c}) = {}", nested(false, c));
        println!("break_value({c}) = {}", break_value(c));
        println!("in_arm({c}, true) = {}", in_arm(c, true));
    }
    for x in [1, -1] {
        println!("compared({x}) = {}", compared(x));
    }
}
