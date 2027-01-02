fn make() -> String { String::new() }
fn read(book: &String) {}
fn take(book: String) {}

fn first_break(mut book: String, stop: bool) {
    loop {
        if stop {
            break;
        }
        book = make();
        take(book);
    }
}

fn stop_or_skip(mut book: String, open: bool, stop: bool) {
    while open {
        if stop {
            break;
        }
        book = make();
        take(book);
    }
}

fn replace_before_break(mut book: String, stop: bool) {
    loop {
        if stop {
            book = make();
            break;
        }
        book = make();
        take(book);
    }
    take(book);
}

fn replace_after_break(mut book: String, stop: bool) {
    loop {
        if stop {
            break;
        }
        book = make();
        take(book);
    }
    book = make();
    take(book);
}

fn replace_after_while(mut book: String, open: bool, stop: bool) {
    while open {
        if stop {
            break;
        }
        book = make();
        take(book);
    }
    book = make();
    take(book);
}

fn skip_only(mut book: String, open: bool, stop: bool) {
    while open {
        book = make();
        take(book);
        if stop {
            break;
        }
    }
}

fn always_replace(mut book: String, stop: bool) {
    loop {
        let next = make();
        take(book);
        book = next;
        if stop {
            break;
        }
    }
    read(&book);
}

fn assign_when_stopping(stop: bool) {
    let book: String;
    loop {
        if stop {
            book = make();
            break;
        }
    }
    take(book);
}

fn choose_when_to_assign(first: bool, second: bool) {
    let book: String;
    loop {
        if first {
            book = make();
            break;
        }
        if second {
            book = make();
            break;
        }
    }
    take(book);
}

fn two_destinations(book: String, send: bool, stop: bool) {
    loop {
        if send {
            take(book);
            break;
        }
        if stop {
            break;
        }
        read(&book);
    }
}

fn change_of_mind(book: String, send: bool, stop: bool) {
    let mut ticket = book;
    loop {
        if send {
            take(ticket);
            break;
        }
        if stop {
            break;
        }
        ticket = make();
    }
}

fn choose_then_read(book: String, first: bool, stop: bool) {
    loop {
        if first {
            break;
        }
        if stop {
            break;
        }
    }
    read(&book);
}
