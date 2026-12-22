fn main() {
    let words = vec![String::from("a")];
    let mut found = None;
    if words.len() > 0 {
        found = Some(&words[0]);
    }
    println!("{found:?}");
    drop(words);
}
