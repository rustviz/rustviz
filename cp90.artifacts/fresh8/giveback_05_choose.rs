fn longer(first: String, second: String) -> String {
    if first.len() >= second.len() {
        first
    } else {
        second
    }
}

fn main() {
    let city = String::from("Hamburg");
    let river = String::from("Elbe");
    let copy = river.clone();
    let winner = longer(city, river);
    println!("the longer one is {}", winner);
    println!("the river was {}", copy);
}
