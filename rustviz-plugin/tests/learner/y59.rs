struct User {
    name: String,
    nick: Option<String>,
}
fn label(u: &mut User) -> &mut String {
    match u.nick {
        Some(ref mut n) => n,
        None => &mut u.name,
    }
}
fn main() {
    let mut u = User { name: String::from("al"), nick: None };
    let l = label(&mut u);
    l.push('!');
    println!("{} {:?}", u.name, u.nick);
}
