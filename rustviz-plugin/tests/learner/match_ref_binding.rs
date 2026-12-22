struct User {
    name: String,
    nick: Option<String>,
}
fn main() {
    let user = User { name: String::from("Robert"), nick: Some(String::from("Bob")) };
    let shown = match user.nick {
        Some(ref nick) if !nick.is_empty() => nick,
        _ => &user.name,
    };
    println!("hello {shown}");
    let User { ref name, .. } = user;
    println!("{name}");
    let nick = user.nick;
    println!("{nick:?}");
}
