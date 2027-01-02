fn make() -> String { String::new() }
fn take(book: String) {}
fn read(book: &String) {}
fn touch(book: &mut String) {}
fn test(book: String) -> bool { false }
fn ready(book: &String) -> bool { false }

fn borrow_at_break(mut book: String, stop: bool) {
    let r = &book;
    loop {
        read(r);
        if stop {
            let change = &mut book;
            touch(change);
            break;
        }
    }
}

fn borrow_again_after_writing(mut book: String, stop: bool) {
    let mut r: &String;
    loop {
        r = &book;
        if stop {
            break;
        }
        book = make();
    }
    read(r);
}

fn return_the_reference(r: &mut String, stop: bool) {
    loop {
        touch(r);
        if stop {
            break;
        }
    }
    touch(r);
}

fn reset_before_leaving(mut book: String, stop: bool) {
    while test(book) {
        if stop {
            break;
        }
        book = make();
    }
}

fn take_at_the_last_test(mut book: String, stop: bool) {
    while test(book) {
        book = make();
        if stop {
            break;
        }
    }
}

fn use_in_the_test(mut book: String, stop: bool) {
    while ready(&book) {
        if stop {
            break;
        }
        book = make();
    }
    take(book);
}

fn write_at_break(mut book: String, stop: bool) {
    let r = &book;
    while ready(r) {
        if stop {
            book = make();
            break;
        }
        read(r);
    }
    take(book);
}

fn take_then_restore(mut book: String, stop: bool) {
    loop {
        take(book);
        if stop {
            break;
        }
        book = make();
    }
}

fn skip_or_take(mut book: String, open: bool, stop: bool) {
    while open {
        take(book);
        if stop {
            break;
        }
        book = make();
    }
}

fn read_the_last_copy(first: String, second: String, stop: bool, send: bool) {
    let mut r = &first;
    loop {
        if stop {
            break;
        }
        r = &second;
    }
    if send {
        read(r);
    }
}

fn before_or_after_a_match(book: String, first: bool, stop: bool) {
    loop {
        match first {
            true => { break; }
            false => { read(&book); }
        }
        if stop {
            break;
        }
    }
    read(&book);
}

fn two_calls(book: String, stop: bool) {
    let r = &book;
    loop {
        read(r);
        read(r);
        if stop {
            break;
        }
    }
    take(book);
}
