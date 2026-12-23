fn main() {
    let lines = ["# title", "", "milk", "eggs"];
    let mut items = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        items.push(line.to_string());
    }
    println!("{items:?}");
}
