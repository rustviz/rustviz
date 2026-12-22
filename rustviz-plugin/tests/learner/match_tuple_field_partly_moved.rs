fn main() {
    let entry = (String::from("key"), Some(String::from("value")), 3);
    match entry.1 {
        Some(value) if entry.2 > 5 => println!("many {value}"),
        Some(value) => println!("few {value}"),
        None => println!("empty"),
    }
    let name = entry.0;
    println!("{name} {}", entry.2);
}
