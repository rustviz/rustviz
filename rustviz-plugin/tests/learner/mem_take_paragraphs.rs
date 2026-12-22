fn main() {
    let text = "red\ngreen\n\nblue\n";
    let mut group = Vec::new();
    let mut groups = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            groups.push(std::mem::take(&mut group));
        } else {
            group.push(line.to_string());
        }
    }
    if !group.is_empty() {
        groups.push(group);
    }
    println!("{groups:?}");
}
