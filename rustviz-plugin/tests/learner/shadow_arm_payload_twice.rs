fn main() {
    let value = Some(String::from("7"));
    let value = match value {
        Some(value) => match value.parse::<i32>() {
            Ok(value) => value * 2,
            Err(_) => {
                println!("bad number: {value}");
                return;
            }
        },
        None => 0,
    };
    println!("{value}");
}
