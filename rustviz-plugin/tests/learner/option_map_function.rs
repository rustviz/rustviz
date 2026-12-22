fn shout(word: String) -> String {
    word + "!"
}
fn main() {
    let word = Some(String::from("hey"));
    let empty: Option<String> = None;
    let loud = word.map(shout);
    let quiet = empty.map(shout).unwrap_or_else(|| String::from("..."));
    if let Some(ref w) = loud {
        println!("{w}");
    }
    println!("{quiet} {loud:?}");
}
