fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        if line.len() + word.len() > width {
            lines.push(line);
            line = String::new();
        }
        line.push_str(word);
        line.push(' ');
    }
    lines.push(line);
    lines
}

fn main() {
    let text = "the cat sat on the mat";
    let lines = wrap(text, 9);
    for line in &lines {
        println!("{}|", line.trim_end());
    }
    println!("{}", lines.len());
}
