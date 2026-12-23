fn choose(a: bool, b: bool) -> Option<String> {
    let value = loop {
        if a { break Some(String::new()); }
        if b { break None; }
        break Some(String::from("other"));
    };
    value
}
