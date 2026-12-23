fn meet(first: Option<String>, second: Option<String>) -> String {
    if let Some(a) = first {
        if let Some(b) = second {
            return format!("{a} and {b}");
        }
        return a;
    }
    println!("nobody came");
    String::from("nobody")
}
