fn write(mut b: Box<String>, condition: bool) {
    if condition {
        match b.as_str() {
            "foo" | "bar" => b.push_str("abc"),
            _ => println!("{}", b),
        }
    }
}
