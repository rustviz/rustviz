fn main() {
    let poem = String::from("roses are red");
    let text = &poem;
    let count_words = move || text.split(' ').count();
    let words = count_words();
    println!("{text}: {words}");
    if words > 2 {
        println!("again: {}", count_words());
    }
    let archive = poem;
    println!("{archive}");
}
