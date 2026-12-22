fn main() {
    let mut buffer = String::new();
    let mut lines = Vec::new();
    for symbol in "ab;c".chars() {
        match symbol {
            ';' => {
                lines.push(buffer);
                buffer = String::new();
            }
            other => buffer.push(other),
        }
    }
    if !buffer.is_empty() {
        lines.push(buffer);
    }
    println!("{lines:?}");
}
