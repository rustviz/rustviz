fn show(a: Option<String>, c: bool) {
    if let Some(x) = a && c {
        println!("shown");
    }
}
