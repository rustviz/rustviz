fn run(c: bool, d: bool) -> String {
    loop {
        let a = String::from("a");
        let b = String::from("b");
        if c { break if d { a } else { b }; }
    }
}
