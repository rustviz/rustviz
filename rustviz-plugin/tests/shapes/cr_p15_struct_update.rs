// shape: fields: struct update ..old that moves one String field and copies an i32.
// Found by crtri (probes/src/p15_struct_update.rs).
struct S { a: String, b: String, n: i32 }
fn main() {
    let old = S { a: String::from("a"), b: String::from("b"), n: 1 };
    let s = String::from("x");
    let new = S { a: s, ..old };
    println!("{} {} {} {}", new.a, new.b, new.n, old.a);
}
