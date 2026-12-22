fn make() -> String {
    String::from("workshop")
}

fn main() {
    let title: &String = &make();
    let short = &make()[..4];
    let mut lines: Vec<&str> = Vec::new();
    for ch in title.chars() {
        if ch == 'k' {
            break;
        }
        lines.push(short);
    }
    println!("{} {}", title, lines.len());
}
