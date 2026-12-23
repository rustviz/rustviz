fn sign(number: i32) -> String {
    let mut text = String::from("number ");
    if number > 0 {
        text.push('+');
    } else if number < 0 {
        text.push('-');
    } else {
        text.clear();
    }
    println!("{text}");
    text
}
