fn main() {
    let title = String::from("list");
    for word in ["ab", "", "cd"] {
        let Some(letter) = word.chars().next() else {
            continue;
        };
        let kept = &title;
        println!("{kept} {letter}");
    }
    println!("{title}");
}
