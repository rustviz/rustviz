fn pick(first: String, second: String, wanted: usize) -> String {
    if first.len() == wanted {
        first
    } else if second.len() == wanted {
        second
    } else {
        format!("{first}{second}")
    }
}
fn main() {
    let word = pick(String::from("tea"), String::from("milk"), 4);
    println!("{word}");
}
