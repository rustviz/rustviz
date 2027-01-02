fn make() -> String { String::new() }
fn take(book: String) {}
fn read(book: &String) {}

fn leave_once(book: String) {
    loop {
        take(book);
        break;
    }
}

fn set_once() {
    let book: String;
    loop {
        book = make();
        break;
    }
    take(book);
}

fn early_exit(open: bool, close: bool, book: String) {
    while open {
        if close {
            break;
        }
        read(&book);
    }
    take(book);
}

fn close_a_book(open: bool, close: bool, book: String) {
    while open {
        let copy = make();
        if close {
            break;
        }
        take(copy);
    }
    take(book);
}

fn leave_with_a_reference(ready: bool, book: String) {
    let r = &book;
    loop {
        if ready {
            break;
        }
        read(r);
    }
    read(r);
}

fn leave_from_either_arm(open: bool, late: bool) {
    while open {
        let book = make();
        if late {
            take(book);
            break;
        }
        break;
    }
}

fn one_exit(open: bool) {
    while open {
        break
    }
}

fn at_the_end(stop: bool) {
    loop {
        if stop {
            break
        }
    }
}

fn two_exits(open: bool, stop: bool) {
    while open {
        if stop {
            break;
        } else {
            break;
        }
    }
}
