fn f(c: u8, s: String) -> String {
    match c {
        b'a' => s,
        b'b' => { drop(s); String::new() }
        _ => String::new(),
    }
}
