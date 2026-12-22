fn shift(text: &str, by: u8) -> String {
    let mut secret = String::with_capacity(text.len());
    for letter in text.chars() {
        let new = if letter.is_ascii_lowercase() {
            let place = (letter as u8 - b'a' + by) % 26;
            (b'a' + place) as char
        } else {
            letter
        };
        secret.push(new);
    }
    secret
}

fn main() {
    let message = String::from("meet at ten");
    let secret = shift(&message, 3);
    println!("{message} -> {secret}");
    println!("{}", shift(&secret, 23) == message);
}
