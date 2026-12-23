fn decode(a: Option<u8>, b: Option<String>) -> String {
    let out;
    match a {
        Some(1) => match b {
            Some(s) => out = s,
            None => return String::from("missing"),
        },
        Some(_) => out = String::from("other"),
        None => panic!("no code"),
    }
    out
}
