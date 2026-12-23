fn delivery(day: Option<u32>) -> String {
    let text;
    if let Some(number) = day {
        text = format!("on day {number}");
    } else {
        text = String::from("some day");
    }
    println!("delivered {text}");
    text
}
