fn main() {
    let mut words = vec![
        String::from("apple"),
        String::from("banana"),
        String::from("cherry"),
    ];
    let mut target: Option<&mut String> = None;
    for w in words.iter_mut() {
        if w.starts_with('b') {
            target = Some(w);
            break;
        }
    }
    if let Some(found) = target {
        found.push_str("!");
    }
    println!("{:?}", words);
}
