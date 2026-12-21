// shape: strings: split_whitespace().max_by_key() returning &str.
// Found by ver13b (probes/fresh/f18_longest_word.rs).
fn longest_word(text: &str) -> &str {
    text.split_whitespace().max_by_key(|w| w.len()).unwrap_or("")
}
fn main() {
    let owned = String::from("the quick brownish fox");
    let w = longest_word(&owned);
    let upper = w.to_uppercase();
    println!("{w} {upper}");
    let w2 = longest_word("a bb");
    println!("{w2}");
    drop(owned);
}
