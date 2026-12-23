pub fn f(s: String, c: bool, k: u8) -> String {
    let r = if c {
        match k {
            0 => s,
            _ => String::from("z"),
        }
    } else {
        String::from("e")
    };
    r
}
