fn main() {
    let mut title: Option<String> = std::env::args().nth(1);
    match title {
        Some(ref text) => println!("{text}"),
        None => title = Some(String::from("Untitled")),
    }
    if title.is_none() {
        return;
    }
    println!("{title:?}");
}
