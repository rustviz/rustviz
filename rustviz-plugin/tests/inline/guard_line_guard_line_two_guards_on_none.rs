fn parse(line: &str) -> usize {
    match line.split_once(' ') {
        Some(("add", text)) => text.len(),
        None if line == "undo" => 1,
        None if line == "quit" => 2,
        _ => 0,
    }
}

fn main() {
    println!("{}", parse("undo"));
}
