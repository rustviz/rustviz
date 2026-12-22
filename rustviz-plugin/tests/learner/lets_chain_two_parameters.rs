fn greet(first: Option<String>, last: Option<String>) -> String {
    if let Some(first) = first
        && let Some(last) = last
    {
        return format!("{first} {last}");
    }
    String::from("guest")
}

fn main() {
    let name = Some(String::from("Grace"));
    println!("{}", greet(name, None));
    let first = Some(String::from("Alan"));
    let last = Some(String::from("Turing"));
    println!("{}", greet(first, last));
}
