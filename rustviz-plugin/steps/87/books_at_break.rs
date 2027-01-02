fn make() -> String { String::new() }
fn read(book: &String) {}
fn take(book: String) {}
fn touch(book: &mut String) {}

fn drop_at_break(send: bool) {
    loop {
        let book = make();
        if send {
            take(book);
        }
        break;
    }
}

fn before_break(ready: bool, send: bool) {
    loop {
        let book = make();
        if ready {
            let cover = make();
            if send {
                take(book);
            }
            break;
        }
        read(&book);
    }
}

fn same_drop_different_breaks(first: bool) {
    loop {
        let book = make();
        if first {
            break;
        }
        break;
    }
}

fn three_books(first: bool, second: bool) {
    loop {
        let a = make();
        let b = make();
        if first {
            let c = make();
            break;
        }
        take(a);
        if second {
            break;
        }
        take(b);
    }
}

fn close_the_inner_block() {
    loop {
        let book = make();
        {
            let cover = make();
            break;
        }
    }
}

fn no_book() {
    loop { break; }
}

fn one_line(stop: bool, book: String) {
    while stop { let copy = make(); if stop { take(copy); break; } break; } read(&book);
}

fn choose_when_to_stop(day: bool, open: bool, closed: bool) {
    while day {
        if open {
            if closed {
                break;
            }
        }
        if closed {
            break;
        }
        let book = make();
    }
}

fn leave_a_match(stop: bool, book: String) {
    loop {
        match stop {
            true => break,
            false => read(&book),
        }
    }
}

fn leave_either_way(stop: bool, book: String) {
    loop {
        match stop {
            true => { take(book); break; }
            false => { break; }
        }
    }
}

fn choice_before_break(send: bool, stop: bool) {
    loop {
        let book = make();
        match send {
            true => take(book),
            false => read(&book),
        }
        if stop {
            break;
        }
    }
}

fn two_different_closes(stop: bool) {
    loop {
        let first = make();
        if stop {
            let second = make();
            let third = make();
            break;
        }
        let last = make();
    }
}
