fn main() {
    let input = ["  red ", "", "blue"];
    let mut buffer = String::new();
    let mut longest = 0;
    for line in input {
        buffer.push_str(line);
        let word = buffer.trim();
        if word.is_empty() {
            println!("empty line");
            continue;
        }
        longest = longest.max(word.len());
        println!("read {word}");
        buffer.clear();
    }
    println!("{longest} {buffer:?}");
}
