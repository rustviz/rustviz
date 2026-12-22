fn main() {
    let hour = 15;
    let part;
    if hour < 12 {
        part = String::from("morning");
    } else {
        part = String::from("afternoon");
    }
    let greet = |name: &str| println!("good {part}, {name}");
    greet("Ana");
    if hour > 18 {
        return;
    }
    greet("Bo");
    println!("{}", part.len());
}
