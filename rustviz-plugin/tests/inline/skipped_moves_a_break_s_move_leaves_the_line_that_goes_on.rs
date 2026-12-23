fn run(c: bool) -> String {
    loop {
        let p = (String::from("a"), String::from("b"));
        if c { break p.0; }
    }
}
