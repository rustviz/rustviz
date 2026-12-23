fn check(s: &String) -> bool { s.len() > 0 }
fn run() {
    let a = String::from("hello");
    let b = String::from("hi");
    let mut q = &b;
    if let true = check(q) && { q = &a; q.len() > 3 } {
        println!("{}", q);
    } else {
        println!("no");
    }
}
