fn read(n: i32) {}
fn use_book(book: &String) {}
fn take(book: String) {}
fn make() -> String { String::new() }

fn empty_range(n: i32) {
    for i in 0..n {}
}

fn number_pages(n: i32) {
    for i in 0..n {
        read(i);
    }
    read(n);
}

fn count_pages(mut n: i32) {
    for mut i in 1..n {
        n = 0;
        i = 2;
        read(i);
    }
}

fn from_the_start(start: i32, n: i32) {
    for page in start..n {
        read(page);
    }
}

fn another_copy(n: i32) {
    for i in 0..n {
        let copy = make();
        take(copy);
    }
}

fn send_one_book(n: i32, book: String) {
    for i in 0..n {
        take(book);
        break;
    }
}

fn use_the_index(skip: bool, n: i32, book: String) {
    let r = &book;
    for i in 0..n {
        if skip {
            continue;
        }
        use_book(r);
        read(i);
    }
    take(book);
}

fn two_books(n: i32, first: String, second: String) {
    let mut p = &first;
    for i in 0..n {
        use_book(p);
        p = &second;
    }
    use_book(p);
}

fn read_ten() {
    for i in 0..10 {
        read(i);
    }
}

fn no_items() {
    for i in 0..0 {
        read(i);
    }
}

fn skip_to_the_next(n: i32) {
    'pages: for i in 0..n {
        continue 'pages;
    }
}

fn use_every_page(n: i32) {
    for i in 0..=n {
        read(i);
    }
}
