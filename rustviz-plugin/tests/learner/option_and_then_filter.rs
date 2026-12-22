fn parse(text: String) -> Option<i32> {
    text.parse().ok()
}
fn main() {
    let raw = Some(String::from("12"));
    let number = raw.and_then(parse);
    let checked = number.filter(|n| *n > 10);
    let Some(n) = checked else {
        println!("nothing");
        return;
    };
    let result: Result<i32, String> = if n % 2 == 0 { Ok(n) } else { Err(String::from("odd")) };
    match result {
        Ok(even) => println!("{even}"),
        Err(why) => println!("{why}"),
    }
}
