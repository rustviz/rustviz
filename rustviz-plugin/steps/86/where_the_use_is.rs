fn take(s: String) {}

fn take_after_the_loop(c: bool) {
    let mut s = String::new();
    while c {
        s = String::new();
    }
    take(s);
}

fn replace_before_any_use(c: bool, mut book: String) {
    while c {
        book = String::new();
    }
}

fn read(book: &String) {}
fn touch(book: &mut String) {}
fn check(ticket: String) -> bool { false }

fn read_after_the_loop(c: bool, book: String) {
    while c {
    }
    read(&book);
}

fn give_back_the_book(c: bool, book: String) -> String {
    while c {
    }
    book
}

fn return_the_book(c: bool, book: String) -> String {
    while c {
    }
    return book;
}

fn use_the_address(c: bool, r: &mut String) {
    while c {
    }
    touch(r);
}

fn borrow_after_the_loop(c: bool, mut book: String) {
    let m = &mut book;
    while c {
        let r = &*m;
        read(r);
    }
    *m = String::new();
}

fn write_after_the_loop(c: bool, mut book: String) {
    let m = &mut book;
    while c {
    }
    *m = String::new();
}

fn take_at_the_test(mut ticket: String) {
    while check(ticket) {
        ticket = String::new();
    }
}

fn take_in_the_body(c: bool, mut book: String) {
    while c {
        take(book);
        book = String::new();
    }
}

fn move_in_an_empty_body(c: bool, book: String) {
    while c {
    }
}
