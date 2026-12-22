fn main() {
    let saved: Result<String, String> = Err(String::from("disk full"));
    let mut warnings = Vec::new();
    let text = saved.unwrap_or_else(|reason| {
        warnings.push(reason);
        String::from("empty")
    });
    println!("{text}");
    println!("{warnings:?}");
}
