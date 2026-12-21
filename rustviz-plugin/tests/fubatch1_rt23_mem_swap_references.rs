// fubatch1 item 1 (red team rt23, F4): `mem::swap(&mut r1, &mut r2)` puts
// the reference to b in r1 and the one to a in r2 (runtime: "r1=beta,
// r2=alpha"). Each slot's referent after the swap comes from MIR (the
// swap's slots, `slot_writes`); the borrow checker keeps both loans in
// both lifetimes (invariance of `&mut &String`).
use std::mem;

fn main() {
    let a = String::from("alpha");
    let b = String::from("beta");
    let mut r1 = &a;
    let mut r2 = &b;
    println!("before: {} {}", r1, r2);
    mem::swap(&mut r1, &mut r2);
    println!("after: r1={}, r2={}", r1, r2);
}
