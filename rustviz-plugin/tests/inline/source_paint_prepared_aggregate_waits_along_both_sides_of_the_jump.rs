struct Split(String, String);
fn aggregate_initializer(c: bool, a: String) {
    let result = if let binding = a {
        if c { return; }
        Split(binding, String::new())
    } else {
        Split(String::new(), String::new())
    };
    println!("{}", result.1);
}
