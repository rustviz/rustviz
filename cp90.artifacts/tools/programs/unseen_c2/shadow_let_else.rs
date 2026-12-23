fn double_first(text: &str) -> Result<i32, String> {
    let Some(first) = text.split(' ').next() else {
        return Err("No words".to_string());
    };
    let first = first.trim_matches(',');
    let Ok(first) = first.parse::<i32>() else {
        return Err(format!("{} is not a number", first));
    };
    let doubled = {
        let factor = 2;
        first * factor
    };
    Ok(doubled)
}

fn main() {
    let text = String::from("21, 5 and 7");
    let result = double_first(&text);
    let result = result.unwrap_or(-1);
    println!("{} -> {}", text, result);
}
