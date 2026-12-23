fn add_greeting(mut text: String) -> String {
    text.push_str(", nice to meet you");
    text
}

fn shout(text: String) -> String {
    text.to_uppercase()
}

fn main() {
    let message = String::from("Hello");
    let message = add_greeting(message);
    println!("{}", message);

    let loud = shout(message);
    println!("{}", loud);
}
