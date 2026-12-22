fn main() {
    let inputs = vec![Some(String::from("4")), None, Some(String::from("7"))];
    let mut total = 0;
    for input in inputs {
        let text = match input {
            Some(text) => text,
            None => continue,
        };
        let number: i32 = text.parse().unwrap_or(0);
        total += number;
        println!("added {text}");
    }
    println!("{total}");
}
