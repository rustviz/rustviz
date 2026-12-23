fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if !current.is_empty() && current.len() + 1 + word.len() > width {
            lines.push(current);
            current = String::new();
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn main() {
    let poem = String::from("the quick brown fox jumps");
    let lines = wrap(&poem, 10);
    for (i, line) in lines.iter().enumerate() {
        println!("{}: {}", i + 1, line);
    }
    let last = lines.last().cloned();
    let joined = lines.join("/");
    println!("{joined} {last:?}");
}
