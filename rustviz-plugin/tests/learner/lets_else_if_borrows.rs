fn main() {
    let short = String::from("hi");
    let long = String::from("good morning");
    let hour = 9;
    let greeting = if hour < 6 {
        "..."
    } else if hour < 12 {
        &long
    } else {
        &short
    };
    println!("{greeting}");
    drop(long);
    println!("{short}");
}
