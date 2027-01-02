fn take(book: String) {}
fn read(book: &String) {}

fn move_twice(book: String) {
    loop {
        take(book);
    }
}

fn write_before_next_read(mut book: String) {
    let r = &book;
    loop {
        read(r);
        book = String::new();
    }
}
