fn take(s: String) -> bool { s.is_empty() }
fn f(a: String, c: bool) {
    if c && take(a) {
        println!("yes");
    } else {
        println!("no");
    }
    println!("end");
}
