fn run(p: (String, String), s: String, c: u8) -> String {
    match c {
        0 => { drop(p.0); return String::new(); }
        1 => return s,
        _ => {}
    }
    println!("on");
    p.1
}
