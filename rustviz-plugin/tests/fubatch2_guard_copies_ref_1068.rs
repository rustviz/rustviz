fn main() {
    let s = String::from("a");
    let t = String::from("b");
    let q = &s;
    let mut r = &t;
    match Some(1) {
        Some(_) if { r = q; r.len() > 3 } => println!("{}", r),
        _ => println!("{}", r),
    }
}
