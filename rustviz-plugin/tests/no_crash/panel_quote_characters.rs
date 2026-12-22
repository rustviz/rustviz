// A quote as a character must not start a string for the rest of the line.
fn main() {
    println!("{}", '"'); let count = 1; println!("{count}");
    let kept: String = "a\"b".chars().filter(|c| *c != '"').collect(); let size = kept.len();
    let byte = b'"'; println!("{size} {byte}");
}
