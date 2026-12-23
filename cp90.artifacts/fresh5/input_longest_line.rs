fn longest_line(text: &str) -> &str {
    let mut longest = "";
    for line in text.lines() {
        if line.len() > longest.len() {
            longest = line;
        }
    }
    longest
}

fn main() {
    let text = String::from("one line\nanother longer line\nend");
    let longest = longest_line(&text);
    println!("Longest: {}", longest);
    println!("The text has {} bytes", text.len());
}
