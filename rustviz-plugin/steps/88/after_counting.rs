fn take(book: String) {}
fn use_book(book: &String) {}

fn no_visits(book: String) {
    for i in 0..0 {
        take(book);
    }
}

fn one_visit(book: String) {
    for i in 0..1 {
        take(book);
    }
}

fn after_a_break(book: String) {
    for i in 0..1 {
        take(book);
        break;
    }
    take(book);
}

fn maybe_a_copy(book: String) {
    let copy: String;
    for i in 0..1 {
        copy = book;
        break;
    }
    take(copy);
}

fn write_twice(n: i32) {
    let number: i32;
    for i in 0..n {
        number = i;
    }
}

fn later_read(n: i32, book: String) {
    let r = &book;
    for i in 0..n {
        use_book(r);
        take(book);
    }
}
