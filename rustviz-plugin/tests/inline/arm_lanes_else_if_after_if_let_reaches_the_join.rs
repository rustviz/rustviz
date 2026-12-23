fn main() {
    let word: Option<String> = Some(String::from("hi"));
    let n = 3;
    let chosen = if let Some(w) = word {
        w
    } else if n > 2 {
        String::from("big")
    } else {
        String::from("small")
    };
    println!("{chosen}");
}
