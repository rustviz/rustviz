fn main() {
    let nickname: Option<String> = None;
    let name = Some(String::from("Margaret"));
    let shown = match nickname {
        Some(nick) => nick,
        None => match name {
            Some(full) if full.len() > 10 => full[..10].to_string(),
            Some(full) => full,
            None => String::from("guest"),
        },
    };
    println!("hello {shown}");
}
