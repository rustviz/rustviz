fn make() -> String { String::new() }
fn take(book: String) {}
fn read(book: &String) {}

fn skip_the_repair(skip: bool, mut book: String) {
    loop {
        take(book);
        if skip {
            continue;
        }
        book = make();
    }
}

fn assign_before_continue(skip: bool) {
    let book: String;
    loop {
        book = make();
        if skip {
            continue;
        }
        break;
    }
    take(book);
}

fn need_the_next_read(skip: bool, mut book: String) {
    let r = &book;
    loop {
        read(r);
        if skip {
            book = make();
            continue;
        }
        break;
    }
}

fn borrow_the_moved_copy(open: bool, skip: bool) {
    while open {
        let copy = make();
        take(copy);
        if skip {
            continue;
        }
        let r = &mut copy;
    }
}
