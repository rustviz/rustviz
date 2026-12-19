struct P { h: String, n: i32 }
fn main() {
    let mut h = String::from("old");
    let mut n = 0;
    let p = P { h: String::from("a"), n: 1 };
    P { h, n } = p;
    println!("{} {}", h, n);
}
