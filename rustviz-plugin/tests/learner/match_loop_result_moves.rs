fn main() {
    let mut errors = Vec::new();
    for text in ["4", "x"] {
        let parsed: Result<i32, String> = text.parse().map_err(|_| format!("bad {text}"));
        match parsed {
            Ok(n) if n > 3 => println!("big {n}"),
            Ok(n) => println!("small {n}"),
            Err(message) => errors.push(message),
        }
    }
    println!("{errors:?}");
}
