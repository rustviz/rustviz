fn main() {
    let words = ["red", "green", "blue"];
    let mut line = String::new();
    for (i, word) in words.iter().enumerate() {
        if i > 0 {
            line.push_str(", ");
        }
        line += word;
    }
    let view = line.as_str();
    println!("{view}");
    line.insert(0, '>');
    println!("{line}");
}
