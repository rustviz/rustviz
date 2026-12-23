fn rate(stars: u32) -> String {
    let text;
    if stars > 5 {
        return String::from("too many stars");
    }
    if stars == 0 {
        text = String::from("not rated");
        return text;
    }
    text = "*".repeat(stars as usize);
    println!("{text}");
    text
}
