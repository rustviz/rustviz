fn lookup(id: u32) -> Option<String> {
    if id == 1 { Some(String::from("Ana")) } else { None }
}
fn main() {
    let request = Some(1);
    let reply = match request {
        Some(id) if let Some(name) = lookup(id) => name,
        Some(id) => format!("no user {id}"),
        None => String::from("no request"),
    };
    println!("{reply}");
}
