fn clean_lines(input: &str) -> Vec<String> {
    let mut result = Vec::new();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        result.push(line.to_string());
    }
    result
}

fn main() {
    let input = "# shopping\nmilk\n\n  bread  \n# end";
    let lines = clean_lines(input);
    for (number, line) in lines.iter().enumerate() {
        println!("{}. {}", number + 1, line);
    }
    println!("{} lines kept", lines.len());
}
