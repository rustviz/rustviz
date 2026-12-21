#![allow(non_snake_case, non_camel_case_types, unused_assignments)]
fn Upper() -> i32 { 3 }
struct lower(i32);
fn slot(c: bool) {
    let n = 1;
    let other = 2;
    let mut r = &n;
    let rr;
    rr = if c { &r } else { &r };
    println!("{rr:?}");
    r = &other;
    println!("{r}");
}
fn referent(c: bool) {
    let mut n = 1;
    let r = &mut n;
    let rr;
    rr = if c { &mut *r } else { &mut *r };
    *rr += 1;
    println!("{n}");
}
fn unique(c: bool) {
    let mut n = 0;
    let r = &mut n;
    let mut f = || { *r += 1; };
    if c { f(); } else { f(); }
    f();
    println!("{n}");
}
fn main() {
    slot(true);
    referent(false);
    unique(true);
    let x = Upper();
    let y = lower(x);
    println!("{}", y.0);
}
