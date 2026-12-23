fn shift_letter(c: char, shift: u8) -> Option<char> {
    if !c.is_ascii_lowercase() {
        return None;
    }
    let position = c as u8 - b'a';
    let shifted = (position + shift) % 26;
    Some((shifted + b'a') as char)
}

fn encrypt(message: &str, shift: u8) -> String {
    let mut output = String::new();
    for c in message.chars() {
        match shift_letter(c, shift) {
            Some(new) => output.push(new),
            None => output.push(c),
        }
    }
    output
}

fn main() {
    let message = String::from("attack at dawn");
    let secret = encrypt(&message, 3);
    println!("{} becomes {}", message, secret);
}
