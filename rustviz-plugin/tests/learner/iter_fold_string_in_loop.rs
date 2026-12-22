fn main() {
    let lines = vec![vec!["a", "b"], vec!["c"]];
    for line in &lines {
        let joined = line.iter().fold(String::new(), |mut text, part| {
            text.push_str(part);
            text
        });
        println!("{joined}");
    }
    println!("{}", lines.len());
}
