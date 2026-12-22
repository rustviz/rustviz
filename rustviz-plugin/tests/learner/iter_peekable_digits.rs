fn main() {
    let input = String::from("12+7");
    let mut chars = input.chars().peekable();
    let mut tokens = Vec::new();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut number = String::from(c);
            while let Some(next) = chars.peek() {
                if !next.is_ascii_digit() {
                    break;
                }
                number.push(*next);
                chars.next();
            }
            tokens.push(number);
        } else {
            tokens.push(c.to_string());
        }
    }
    println!("{input} has {tokens:?}");
}
