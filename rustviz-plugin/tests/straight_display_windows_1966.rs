fn consume(_: String) {}

fn owner_window() {
    let text = String::new();
    consume(text);
}

fn reference_window() {
    let mut value = 7;
    let r = &value;
    let read = *r;
    value += read;
    let _ = value;
}
