fn split_unit(text: &str) -> (&str, &str) {
    for (i, c) in text.char_indices() {
        if !c.is_ascii_digit() {
            return text.split_at(i);
        }
    }
    (text, "")
}

fn main() {
    let mut size = String::from("120cm");
    let (number, unit) = split_unit(&size);
    let doubled = match number.parse::<u32>() {
        Ok(n) => format!("{}{unit}", n * 2),
        Err(_) => String::from("?"),
    };
    size = doubled;
    println!("{size}");
}
