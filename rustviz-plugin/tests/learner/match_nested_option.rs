fn next_line(lines: &mut Vec<&str>) -> Result<Option<String>, String> {
    match lines.pop() {
        Some("!") => Err(String::from("broken pipe")),
        Some(line) => Ok(Some(line.to_string())),
        None => Ok(None),
    }
}
fn main() {
    let mut lines = vec!["two", "one"];
    match next_line(&mut lines) {
        Ok(line) => match line {
            Some(text) => println!("read {text}"),
            None => println!("end of file"),
        },
        Err(error) => println!("error: {error}"),
    }
    println!("{} left", lines.len());
}
