struct P { h: String, n: i32 }
fn upd(p: &mut P) {
    p.h = String::from("new");
    p.n = 2;
}
fn main() {
    let mut p = P { h: String::from("a"), n: 1 };
    upd(&mut p);
    let r = &mut p;
    r.h = String::from("z");
    println!("{}", p.h);
}
