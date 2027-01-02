fn take(book: String) {}
fn read(book: &String) {}
fn make() -> String { String::new() }

fn written_after_a_break(book: String) {
    loop {
        take(book);
        break;
        read(&book);
    }
}

fn another_break() {
    loop {
        break;
        break;
    }
}

fn semicolon_after_the_loop(stop: bool, book: String) {
    loop {
        if stop {
            break
        }
        read(&book);
    };
    take(book);
}

fn jump_on_false(stop: bool, book: String) {
    loop {
        if stop {
            read(&book);
        } else {
            break;
        }
    }
}

fn jump_after_match(stop: bool, open: bool, book: String) {
    while open {
        match stop {
            true => read(&book),
            false => break,
        }
        read(&book);
    }
}

fn first_stop(a: bool, b: bool, c: bool, book: String) {
    loop {
        if a {
            take(book);
            break;
        } else if b {
            read(&book);
        } else if c {
            break;
        }
        read(&book);
    }
}

fn jump_after_a_match_arm(flag: bool, book: String) {
    loop {
        match flag {
            false => { read(&book); }
            true => break,
        }
        break;
    }
    take(book);
}

fn leave_a_loop_with_a_label(flag: bool, book: String) {
    'reading: loop {
        if flag {
            break 'reading;
        }
        read(&book);
    }
}

fn leave_an_arm(stop: bool, book: String) {
    loop {
        let ticket = make();
        if stop {
            let receipt = ticket;
            break;
        }
        take(ticket);
    }
    take(book);
}
