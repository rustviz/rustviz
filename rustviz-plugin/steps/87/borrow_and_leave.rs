fn make() -> String { String::new() }
fn read(book: &String) {}
fn touch(book: &mut String) {}
fn take(book: String) {}

fn borrow_then_leave(open: bool, book: String) {
    let r = &book;
    while open {
        read(r);
        break;
    }
    take(book);
}

fn use_after_leaving(first: String, second: String, stop: bool) {
    let mut r = &first;
    loop {
        if stop {
            break;
        }
        r = &second;
    }
    read(r);
}

fn use_after_while(first: String, second: String, open: bool, stop: bool) {
    let mut r = &first;
    while open {
        r = &second;
        if stop {
            break;
        }
        read(r);
    }
    read(r);
}

fn use_before_or_after(first: String, second: String, stop: bool) {
    let mut r = &first;
    loop {
        read(r);
        if stop {
            break;
        }
        r = &second;
    }
    read(r);
}

fn last_use_at_break(first: String, second: String, stop: bool) {
    let mut r = &first;
    loop {
        if stop {
            read(r);
            break;
        }
        r = &second;
    }
    take(second);
}

fn choose_a_reference(first: String, second: String, left: bool) {
    let r: &String;
    loop {
        if left {
            r = &first;
            break;
        }
        r = &second;
        break;
    }
    read(r);
}

fn final_reader(first: String, second: String, stop: bool) {
    let mut r = &first;
    loop {
        if stop {
            r = &second;
            break;
        }
        read(r);
    }
    read(r);
}

fn break_ends_borrow(book: String, stop: bool) {
    let r = &book;
    loop {
        if stop {
            break;
        }
        read(r);
    }
    take(book);
}

fn write_in_the_loop(mut book: String, close: bool) {
    let r = &mut book;
    loop {
        touch(r);
        if close {
            break;
        }
    }
    take(book);
}

fn use_after_break(mut first: String, mut second: String, stop: bool) {
    let mut r = &mut first;
    loop {
        if stop {
            break;
        }
        touch(r);
        r = &mut second;
    }
    touch(r);
}

fn two_borrows(first: String, second: String, left: bool) {
    let mut r = &first;
    let mut p = &second;
    loop {
        if left {
            break;
        }
        read(p);
        p = r;
        r = &second;
    }
    read(p);
    read(r);
}

fn local_reader(book: String, stop: bool) {
    loop {
        let r = &book;
        if stop {
            break;
        }
        read(r);
    }
    take(book);
}
