use std::collections::HashMap;

fn main() {
    let mut settings = HashMap::from([("size", String::from("12")), ("font", String::from("mono"))]);
    let mut size = 10;
    if let Some(text) = settings.remove("size")
        && let Ok(number) = text.parse::<u32>()
        && number > 0
    {
        println!("read {text}");
        size = number;
    }
    println!("{size} {}", settings.len());
}
