fn main() {
    let mut buffer = String::new();
    let mut lines = Vec::new();
    for ch in "ab;c;".chars() {
        if ch == ';' {
            lines.push(buffer);
            buffer = String::new();
        } else {
            buffer.push(ch);
        }
    }
    println!("{lines:?} {buffer:?}");
}
