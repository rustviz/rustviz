fn greet(nickname: Option<String>, name: String) -> String {
    let shown = match nickname {
        Some(nick) => nick,
        None => name,
    };
    format!("Hi, {}!", shown)
}

fn main() {
    let name = String::from("Alexandra");
    let nickname = Some(String::from("Alex"));

    let greeting = greet(nickname, name.clone());
    println!("{}", greeting);

    let greeting = greet(None, name);
    println!("{}", greeting);
}
