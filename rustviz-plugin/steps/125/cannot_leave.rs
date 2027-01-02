fn find() -> Option<String> { None }
fn read(book: &String) {}
fn take(book: String) {}

fn use_after_the_break(book: String) {
    while let None = find() {
        take(book);
        break;
    }
    read(&book);
}

fn only_one_arm_leaves(book: String) {
    loop {
        match find() {
            None => take(book),
            _ => break,
        }
    }
}

fn read_before_the_next_change(mut book: String, finish: bool) {
    let page = &mut book;
    while let None = find() {
        if finish {
            break;
        }
        read(&book);
        page.push_str(".");
    }
}
