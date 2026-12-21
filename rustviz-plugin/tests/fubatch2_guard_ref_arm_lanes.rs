fn main() {
    let s = String::from("a");
    let t = String::from("b");
    let mut r = &t;
    match Some(1) {
        Some(_) if { r = &s; r.len() > 3 } => println!("{}", r),
        _ => {}
    }
    println!("{}", r);
}
