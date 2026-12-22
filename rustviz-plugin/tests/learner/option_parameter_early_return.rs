fn greet(name: Option<String>, polite: bool) -> String {
    let greeting = String::from("hi");
    if polite {
        if let Some(name) = name {
            return format!("dear {name}");
        }
        println!("no name given");
    }
    greeting
}
fn main() {
    println!("{}", greet(Some(String::from("Lee")), true));
    println!("{}", greet(None, true));
}
