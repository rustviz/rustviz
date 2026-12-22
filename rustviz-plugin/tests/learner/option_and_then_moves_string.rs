fn long_enough(name: String) -> Option<String> {
    if name.len() < 3 {
        return None;
    }
    Some(name)
}

fn main() {
    let typed = Some(String::from("Bo"));
    let checked = typed.and_then(long_enough);
    match checked {
        Some(name) => println!("welcome {name}"),
        None => println!("too short"),
    }
}
