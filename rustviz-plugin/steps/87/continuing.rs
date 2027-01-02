fn make() -> String { String::new() }
fn take(book: String) {}
fn read(book: &String) {}

fn start_again() {
    loop {
        continue;
    }
}

fn repeat_the_test(open: bool) {
    while open {
        continue;
    }
}

fn skip_the_read(open: bool, skip: bool, book: String) {
    while open {
        if skip {
            continue;
        }
        read(&book);
    }
    take(book);
}

fn leave_the_copy(open: bool, skip: bool) {
    while open {
        let copy = make();
        if skip {
            continue;
        }
        take(copy);
    }
}

fn two_ways_to_continue(open: bool, send: bool) {
    while open {
        let copy = make();
        if send {
            take(copy);
            continue;
        }
        continue;
    }
}

fn move_first(skip: bool) {
    loop {
        let copy = make();
        take(copy);
        if skip {
            continue;
        }
    }
}

fn both_arms_continue(send: bool) {
    loop {
        let copy = make();
        if send {
            take(copy);
            continue;
        } else {
            continue;
        }
    }
}

fn either_jump(skip: bool, book: String) {
    loop {
        if skip {
            continue;
        }
        take(book);
        break;
    }
}

fn skip_or_stop(skip: bool, stop: bool, book: String) {
    loop {
        let copy = make();
        if skip {
            continue;
        }
        if stop {
            break;
        }
        take(copy);
    }
    take(book);
}

fn fresh_copy(open: bool, give: bool, skip: bool) {
    while open {
        let copy = make();
        if give {
            take(copy);
        }
        if skip {
            continue;
        }
    }
}

fn last_in_loop(skip: bool, book: String) {
    loop {
        read(&book);
        if skip {
            continue;
        }
    }
}

fn last_in_while(open: bool, skip: bool) {
    while open {
        if skip {
            continue
        }
    }
}

fn one_line(open: bool, skip: bool) {
    while open { if skip { continue; } break; }
}

fn keep_reading() {
    'reading: loop {
        continue 'reading;
    }
}
