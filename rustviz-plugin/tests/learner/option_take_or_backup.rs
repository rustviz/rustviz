fn main() {
    let mut backup = Some(String::from("old notes"));
    let main_copy: Option<String> = None;
    let notes = main_copy.or(backup.take());
    println!("{backup:?}");
    if let Some(text) = notes {
        println!("restored {text}");
        backup = Some(text);
    }
    println!("{backup:?}");
}
