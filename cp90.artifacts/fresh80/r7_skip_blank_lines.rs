fn main() {
    let lines = vec!["name = Ada", "", "# a comment", "role = pilot"];
    let mut kept = Vec::new();

    for line in &lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        kept.push(line.to_string());
    }

    println!("Kept {} of {} lines", kept.len(), lines.len());
    println!("{:?}", kept);
}
