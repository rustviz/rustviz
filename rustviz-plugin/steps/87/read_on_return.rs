fn make() -> String { String::new() }
fn take(book: String) {}
fn read(book: &String) {}
fn touch(book: &mut String) {}
fn ready(book: &String) -> bool { false }

fn use_again(skip: bool, book: String) {
    let r = &book;
    loop {
        read(r);
        if skip {
            continue;
        }
        break;
    }
    take(book);
}

fn choose_the_next_book(skip: bool, first: String, second: String) {
    let mut r = &first;
    loop {
        read(r);
        if skip {
            continue;
        }
        r = &second;
    }
}

fn different_writers(skip: bool, first: String, second: String) {
    let mut r = &first;
    loop {
        read(r);
        if skip {
            r = &first;
            continue;
        }
        r = &second;
    }
}

fn one_required_read(skip: bool, book: String) {
    let r = &book;
    loop {
        if skip {
            read(r);
            continue;
        }
        break;
    }
    take(book);
}

fn before_the_next_test(skip: bool, first: String, second: String) {
    let mut r = &first;
    while ready(r) {
        if skip {
            r = &second;
            continue;
        }
        r = &first;
    }
    read(r);
}

fn reborrow_in_a_loop(skip: bool, mut book: String) {
    let r = &mut book;
    loop {
        if skip {
            touch(r);
            continue;
        }
        touch(r);
        break;
    }
    take(book);
}

fn one_exit(skip: bool, mut book: String) {
    let r = &book;
    loop {
        read(r);
        if skip {
            continue;
        }
        let change = &mut book;
        touch(change);
        break;
    }
}

fn borrow_ends_in_loop(skip: bool, mut book: String) {
    loop {
        let r = &book;
        if skip {
            read(r);
            continue;
        }
        book = make();
        break;
    }
    take(book);
}

fn choose_and_leave(skip: bool, stop: bool, first: String, second: String) {
    let mut r = &first;
    loop {
        read(r);
        if skip {
            r = &second;
            continue;
        }
        if stop {
            break;
        }
        r = &first;
    }
    read(r);
}

fn keep_the_reference(skip: bool, book: String) {
    let r = &book;
    while ready(r) {
        if skip {
            continue;
        }
        read(r);
    }
    take(book);
}
