fn main() {
    let words = vec!["red", "green", "blue"];
    let view = &words;
    let wanted = 2;
    match wanted {
        n if view.len() > n => println!("more than {n}"),
        _ => println!("not enough"),
    }
    println!("{}", words[0]);
}
