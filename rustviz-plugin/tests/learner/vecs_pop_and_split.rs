fn main() {
    let mut pending = vec![String::from("a,b"), String::from("c")];
    let mut letters = Vec::new();
    while let Some(text) = pending.pop() {
        if let Some((head, tail)) = text.split_once(',') {
            pending.push(tail.to_string());
            pending.push(head.to_string());
        } else {
            letters.push(text);
        }
    }
    println!("{letters:?}");
}
