fn main() {
    let sentence = String::from("Rust is fun, 2 day");
    let mut vowels = 0;
    let mut digits = String::new();
    for c in sentence.chars() {
        match c {
            'a' | 'e' | 'i' | 'o' | 'u' => vowels += 1,
            '0'..='9' => digits.push(c),
            ',' => break,
            _ => {}
        }
    }
    let label = if digits.is_empty() { "none" } else { &digits };
    println!("{vowels} vowels, digits: {label}");
    println!("{}", sentence + &digits);
}
