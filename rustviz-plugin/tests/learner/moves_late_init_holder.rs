fn main() {
    let input = Some("  42 ");
    let cleaned;
    let text: &str = match input {
        Some(raw) => {
            cleaned = raw.trim().to_string();
            &cleaned
        }
        None => "0",
    };
    println!("{text}");
}
