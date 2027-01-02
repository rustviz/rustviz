fn make() -> String { String::new() }
fn take(book: String) {}

fn set_if_open(open: bool) {
    let book: String;
    while open {
        book = make();
        break;
    }
    take(book);
}

fn take_again(stop: bool, book: String) {
    loop {
        take(book);
        if stop {
            break;
        }
    }
}
