fn f(t: (Option<String>, Option<String>), c: bool) {
    if let Some(a) = t.0 && let Some(b) = t.1 && c {
        println!("{} {}", a, b);
    } else {
        println!("short");
    }
}
