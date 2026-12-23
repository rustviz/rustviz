fn main() {
    let s = String::from("a");
    let t = String::from("b");
    let q = &s;
    let mut r = &t;
    for n in 0..2 {
        if let Some(_n) = Some(n) && { r = q; r.len() > 3 } {
            println!("{}", r);
        } else {
            println!("{}", r);
        }
    }
}
