fn main() {
    let mut lines = vec![String::from("todo: wash")];
    if let Some(line) = lines.first()
        && let Some(task) = line.strip_prefix("todo: ")
        && !task.is_empty()
    {
        let copy = task.to_uppercase();
        lines.push(copy);
    }
    println!("{lines:?}");
}
