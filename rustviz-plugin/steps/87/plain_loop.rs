fn make() -> String { String::new() }
fn take(book: String) {}
fn read(book: &String) {}

fn empty_loop(book: String) {
    loop {
    }
}

fn with_a_semicolon(book: String) {
    loop {
    };
}

fn replace_the_book(mut book: String) {
    loop {
        take(book);
        book = make();
    }
}

fn move_after_assigning(mut book: String) {
    loop {
        book = make();
        take(book);
    }
}

fn choose_a_local(lend: bool) {
    loop {
        let book = make();
        if lend {
            take(book);
        }
    }
}

fn read_in_every_iteration(book: String) {
    let r = &book;
    loop {
        read(r);
    }
}

fn pass_the_next_book(first: String, second: String) {
    let mut r = &first;
    loop {
        read(r);
        r = &second;
    }
}

fn no_names() {
    loop {}
}

fn no_result(book: String) -> String {
    loop {
    }
}

fn never_returns(book: String) -> ! {
    loop {
    }
}
