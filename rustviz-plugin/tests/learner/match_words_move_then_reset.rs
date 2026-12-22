fn main() {
    let commands = ["add", "send", "add", "clear"];
    let mut draft = String::new();
    let mut outbox = Vec::new();
    for command in commands {
        match command {
            "add" => {
                draft.push_str("word ");
                continue;
            }
            "send" => outbox.push(draft),
            _ => drop(draft),
        }
        draft = String::from("> ");
    }
    println!("{outbox:?} {draft}");
}
