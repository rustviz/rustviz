struct Pair { text: String, data: Vec<String> }
fn pair() -> Pair { Pair { text: "music".to_owned(), data: Vec::new() } }
fn joined() -> (Pair, String) { (pair(), String::new()) }
fn main() {
    let count = pair().text.len();
    let empty = joined().0.data.is_empty();
    let second = joined().1.len();
    let trim = pair().data.pop();
    let take = pair().text.remove(0);
    println!("{count} {empty} {second} {trim:?} {take}");
}
