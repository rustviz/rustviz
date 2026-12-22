fn main() {
    let text = String::from("42abc");
    let mut letters = text.chars().peekable();
    let mut number = 0;
    while let Some(digit) = letters.next_if(|c| c.is_ascii_digit()) {
        number = number * 10 + digit.to_digit(10).unwrap();
    }
    let rest: String = letters.collect();
    println!("{number} and {rest}");
    let owner = text;
    println!("{owner}");
}
