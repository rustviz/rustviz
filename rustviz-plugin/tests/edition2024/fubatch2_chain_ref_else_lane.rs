fn main() {
    let s = String::from("a");
    let t = String::from("b");
    let y = Some(1);
    let mut r = &t;
    if let Some(_n) = y && { r = &s; r.len() > 3 } {
        println!("{}", r);
    } else {
        println!("{}", r);
    }
}
