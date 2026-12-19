struct P { h: String }
fn main() {
    let mut b = Box::new(P { h: String::from("a") });
    b.h = String::from("b");
    let s = b.h;
    b.h = String::from("c");
    let _m = b;
    return;
    println!("{} {}", s, b.h);
}
