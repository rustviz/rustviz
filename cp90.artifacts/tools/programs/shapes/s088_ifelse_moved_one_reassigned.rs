fn main() {
    let mut draft = String::from("Dear all");
    let mut sent = Vec::new();
    let ready = draft.len() > 4;
    if ready {
        sent.push(draft);
        draft = String::new();
    } else {
        draft.push_str("...");
    }
    println!("{draft} {sent:?}");
}
