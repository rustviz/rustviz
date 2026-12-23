fn main() {
    let city = String::from("Lyon");
    let day = 3;
    match day {
        1 => println!("Monday in {city}"),
        2 | 3 => println!("midweek in {city}"),
        _ => println!("somewhere else"),
    }
    println!("{city}");
}
