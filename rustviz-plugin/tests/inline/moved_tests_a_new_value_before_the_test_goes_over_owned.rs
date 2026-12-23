fn take(s: String) -> bool { s.is_empty() }
fn f(o: Option<i32>, mut t: String) {
    if let Some(_) = o && { take(t); t = String::from("new"); !t.is_empty() } {
        println!("yes");
    } else {
        println!("no");
    }
    println!("end");
}
