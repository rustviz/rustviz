fn main() {
    let mut words = vec![String::from("a"), String::from("abc")];
    let mut longest = &words[0];
    for w in &words {
        if w.len() > longest.len() {
            longest = w;
        }
    }
    println!("{longest}");
    words.clear();
}
