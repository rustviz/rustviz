fn describe(temperature: i32) -> String {
    let word = if temperature < 10 {
        "cold"
    } else if temperature < 25 {
        "mild"
    } else {
        "hot"
    };
    let word = word.to_uppercase();
    format!("{} degrees is {}", temperature, word)
}

fn main() {
    let temperature = "17";
    let temperature = temperature.parse::<i32>().unwrap_or(20);
    let text = describe(temperature);
    println!("{}", text);

    let temperature = temperature as f64 * 1.8 + 32.0;
    println!("That is {} in Fahrenheit", temperature);
}
