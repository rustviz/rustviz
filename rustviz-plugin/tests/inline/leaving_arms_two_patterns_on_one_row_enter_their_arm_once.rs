fn main() {
    let s = String::from("s");
    match s.as_str() {
        "hi" | "ab" => println!("1"),
        _ => println!("2"),
    }
}
