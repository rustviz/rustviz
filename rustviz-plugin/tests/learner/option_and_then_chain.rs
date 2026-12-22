fn parse_age(text: String) -> Option<u32> {
    text.parse().ok()
}
fn main() {
    let answer = Some(String::from("41"));
    let next = answer.and_then(parse_age).map(|age| age + 1);
    match next {
        Some(age) => println!("next year: {age}"),
        None => println!("no age"),
    }
}
