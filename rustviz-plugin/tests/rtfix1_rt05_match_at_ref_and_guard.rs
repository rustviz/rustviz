struct Entry {
    key: String,
    value: String,
}

fn main() {
    let item = Some(Entry {
        key: String::from("id"),
        value: String::from("42"),
    });
    let summary = match item {
        Some(ref whole @ Entry { ref key, .. }) if key.len() > 5 => {
            format!("{}={}", whole.key, whole.value)
        }
        Some(moved) => moved.value,
        None => String::from("missing"),
    };
    println!("{}", summary);
}
