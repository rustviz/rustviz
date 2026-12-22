fn main() {
    let age = 70;
    let name = String::from("Rosa");
    let label = if age < 12 {
        String::from("child")
    } else if age >= 65 {
        name
    } else {
        String::from("adult")
    };
    println!("ticket: {label}");
}
