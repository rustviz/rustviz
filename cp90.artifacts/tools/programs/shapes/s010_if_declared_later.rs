fn main() {
    let hour = 14;
    let greeting;
    if hour < 12 {
        greeting = String::from("Good morning");
    } else {
        greeting = String::from("Good afternoon");
    }
    println!("{greeting}");
}
