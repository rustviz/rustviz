fn main() {
    let left = Some(String::from("bread"));
    let right: Option<String> = Some(String::from("jam"));
    let lunch = match (left, right) {
        (Some(a), Some(b)) => format!("{a} and {b}"),
        (Some(only), None) | (None, Some(only)) => only,
        (None, None) => String::from("nothing"),
    };
    println!("{lunch}");
}
