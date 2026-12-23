fn main() {
    let mut text = String::new();
    let mut number = 5;

    while number > 0 {
        text.push_str(&number.to_string());
        text.push(' ');
        number -= 1;
    }

    text.push_str("liftoff");
    println!("{}", text);
}
