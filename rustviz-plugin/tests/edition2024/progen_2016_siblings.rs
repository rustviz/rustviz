fn take_gen<T>(_t: T) {}

fn consume_payload(mut choice: Option<String>) {
    if let Some(item) = &mut choice {
        take_gen(item);
    }
    drop(choice);
}

fn borrowing_vec(s: String, take_arm: bool) {
    if take_arm { let strings = vec![s.as_str()]; }
    drop(s);
}
