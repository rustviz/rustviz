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
