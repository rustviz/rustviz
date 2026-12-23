fn letter_counts(text: &str) -> [u32; 26] {
    let mut counts = [0; 26];
    for byte in text.bytes() {
        if byte.is_ascii_lowercase() {
            let index = (byte - b'a') as usize;
            counts[index] += 1;
        }
    }
    counts
}

fn main() {
    let text = String::from("hello world");
    let counts = letter_counts(&text);

    let mut best = 0;
    for i in 0..counts.len() {
        if counts[i] > counts[best] {
            best = i;
        }
    }
    let letter = (b'a' + best as u8) as char;
    println!("'{}' appears {} times in '{}'", letter, counts[best], text);
}
