fn main() {
    let words = vec!["red", "green", "blue"];
    let mut line = String::new();
    for word in &words {
        line.push_str(word);
        line.push(' ');
    }
    println!("{line} from {}", words.len());
}
