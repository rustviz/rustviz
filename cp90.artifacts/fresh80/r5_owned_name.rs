fn main() {
    let name: Option<String> = Some(String::from("Mateo"));

    match name {
        Some(text) => {
            let shout = text.to_uppercase();
            println!("{} becomes {}", text, shout);
        }
        None => println!("No name given"),
    }

    println!("Done");
}
