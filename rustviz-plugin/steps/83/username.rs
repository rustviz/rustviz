fn main() {
    let name = String::from("Lina");
    let guest = false;

    if name.is_empty() || name == "guest" {
        println!("Welcome, visitor.");
    } else if !guest && name.len() > 16 {
        println!("Please choose a shorter name.");
    } else {
        println!("Welcome, {name}.");
    }
}
