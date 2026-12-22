fn main() {
    let nickname: Option<String> = None;
    let name = Some(String::from("Ann"));
    let shown = match nickname {
        Some(nick) => nick,
        None => match name {
            Some(full) => full,
            None => String::from("guest"),
        },
    };
    println!("{shown}");
}
