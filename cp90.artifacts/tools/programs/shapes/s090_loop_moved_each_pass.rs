fn main() {
    let mut text = String::from("a");
    loop {
        let longer = format!("{text}-{text}");
        if longer.len() > 20 {
            break;
        }
        text = longer;
    }
    println!("{text}");
}
