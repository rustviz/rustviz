struct Letter {
    to: String,
    body: String,
}

fn send(letter: Letter) -> String {
    let to = &letter.to;
    if to.is_empty() {
        return letter.body;
    }
    println!("sending to {to}");
    letter.to
}
