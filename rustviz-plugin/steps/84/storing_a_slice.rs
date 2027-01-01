pub fn store_a_label(label: String) {
    let mut labels = Vec::new();
    labels.push(label.trim());
    println!("{}", labels.len());
}

pub fn store_a_piece(name: String) {
    let mut parts = Vec::new();
    parts.insert(0, &name[..]);
    let all = parts;
    println!("{}", all.len());
}

pub fn keep_the_first(names: Vec<String>, ready: bool) -> bool {
    let mut group = Vec::new();
    group.push(&names[0]);
    ready && !group.is_empty()
}

pub fn store_on_one_line(label: String) {
    let mut labels = Vec::new();
    labels.push(label.as_str()); println!("{}", labels.len());
}

pub fn use_the_last(label: String) {
    let mut labels = Vec::new();
    labels.push(label.trim());
    labels.clear();
    let printed = label;
    println!("{printed}");
}

pub fn without_a_later_read(label: String) {
    let mut labels = Vec::new();
    labels.push(label.trim());
    let saved = label;
    println!("{saved}");
}

pub fn change_the_list(red: String, blue: String) {
    let mut books = vec![&red];
    let first = books;
    books = vec![&blue];
    let saved = red;
    println!("{}", books.len());
}
