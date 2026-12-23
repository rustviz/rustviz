fn choose(a: bool, b: bool) -> Option<String> {
    let value = loop {
        break Some(String::from("other"));
    };
    value
}
