fn f(a: bool, b: bool, s: String, t: String) {
    if a && b {
        drop(s);
    } else {
        drop(t);
    }
    if a && !b { println!("x"); }
}
