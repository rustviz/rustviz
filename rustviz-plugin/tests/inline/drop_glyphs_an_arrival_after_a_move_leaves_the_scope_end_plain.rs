fn main() {
    let word = Some(String::from("hi"));
    if let Some(w) = word
        && w.len() > 1
    {
        println!("{w}");
    }
}
