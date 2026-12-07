// vfix5: every effect in the right side of a `&&` / `||` runs only if the
// left side lets it run, wherever the chain's value goes: a `let`
// initializer, a function's value (tail or `return`), a call argument, a
// `while` condition, a match guard, a nested chain, a closure passed in the
// right side, a temporary made there. Each says its condition, "If `c` is true: …" ("If `c` is
// false: …" for `||`); the left side and the place the chain's value goes
// to are not hedged. `main` is the rustc witness: `consume` prints only
// when the right side runs, and each `D` prints its drop.
struct D(&'static str);
impl Drop for D { fn drop(&mut self) { println!("drop {}", self.0); } }
fn consume(s: D) -> bool { println!("consume({})", s.0); true }
fn report(b: bool) { println!("report({b})"); }
fn check(v: &Vec<i32>) -> bool { v.len() < 3 }
fn grow(v: &mut Vec<i32>) -> bool { v.push(1); true }
fn apply<F: FnOnce() -> bool>(f: F) -> bool { f() }
fn make() -> D { D("temp") }
impl D { fn named(&self) -> bool { !self.0.is_empty() } }

pub fn stored(c: bool) -> bool {
    let s = D("s");
    let ok = c && consume(s);
    ok
}

pub fn returned(c: bool) -> bool {
    let s = D("s");
    c && consume(s)
}

pub fn returned_or(c: bool) -> bool {
    let t = D("t");
    return c || consume(t);
}

pub fn argument(c: bool) {
    let s = D("s");
    report(c && consume(s));
}

pub fn while_condition(c: bool) {
    let mut v = vec![1];
    while c && check(&v) {
        v.push(2);
    }
    let mut n = 0;
    while n < 2 && grow(&mut v) {
        n += 1;
    }
    println!("{v:?}");
}

pub fn guard(o: Option<i32>, v: Vec<i32>) -> i32 {
    match o {
        Some(n) if n > 0 && check(&v) => n,
        _ => 0,
    }
}

pub fn nested(a: bool, b: bool) -> bool {
    let s = D("s");
    let r = a && (b || consume(s));
    r
}

pub fn closure_in_part(c: bool) -> bool {
    let s = D("s");
    let ok = c && apply(move || consume(s));
    ok
}

pub fn temporary(c: bool) -> bool {
    let made = c && make().named();
    made
}

pub fn left_side(c: bool) -> bool {
    let x = D("x");
    let y = D("y");
    let ok = consume(x) && consume(y);
    ok && c
}

fn main() {
    for c in [false, true] {
        println!("stored({c}) = {}", stored(c));
        println!("returned({c}) = {}", returned(c));
        println!("returned_or({c}) = {}", returned_or(c));
        argument(c);
        while_condition(c);
        println!("closure_in_part({c}) = {}", closure_in_part(c));
        println!("left_side({c}) = {}", left_side(c));
        println!("temporary({c}) = {}", temporary(c));
    }
    println!("{}", guard(Some(-1), vec![]));
    println!("{}", guard(Some(1), vec![]));
    for (a, b) in [(false, false), (true, true), (true, false)] { println!("nested = {}", nested(a, b)); }
}
