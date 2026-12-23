fn main() {
    let secret = String::from("b");
    let tries = [Some("a"), None, Some("b")];
    let mut i = 0;
    let hit = loop {
        match tries[i] {
            Some(t) if t == secret => break secret,
            _ => i += 1,
        }
        if i == 3 { break String::new(); }
    };
    println!("{hit}");
}
