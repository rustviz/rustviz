fn take(s: String) -> bool { s.is_empty() }
fn f(a: String, n: i32, c: bool) {
    match n {
        1 if take(a) && c => println!("one"),
        _ => println!("other"),
    }
    println!("end");
}
