fn main() {
    let level = 3;
    let title;
    let greeting: String;
    if level > 2 {
        title = String::from("Dr");
        greeting = title + " Who";
    } else {
        greeting = String::from("hey");
    }
    println!("{greeting}");
}
