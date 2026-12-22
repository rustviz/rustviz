fn main() {
    let input = Some(String::from("12"));
    if let Some(text) = input
        && let Ok(number) = text.parse::<u32>()
        && number > 0
    {
        println!("read {text}");
    }
}
