fn chained(items: &mut Vec<String>) -> Option<usize> {
    let first = items.pop()?;
    let words = vec![first];
    let Some(word) = words.first() else {
        return None;
    };
    let size = word.len();
    match words.get(1) {
        Some(other) => println!("{other}"),
        None => println!("{size}"),
    }
    let last = items.pop()?;
    let count = last.len();
    Some(count)
}

fn in_closure() {
    let add = |text: &str| -> Option<usize> {
        let head = text.chars().next()?;
        let name = String::from(head);
        let copy = name.clone();
        Some(copy.len())
    };
    println!("{:?}", add("a"));
}
