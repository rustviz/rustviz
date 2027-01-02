fn make() -> String { String::new() }
fn take(book: String) {}
fn read(book: &String) {}
fn open() -> bool { false }

fn both_ways(skip: bool) {
    loop {
        if skip {
            continue;
        } else {
            continue;
        }
    }
}

fn use_one_arm(open: bool, send: bool) {
    while open {
        let book = make();
        match send {
            true => continue,
            false => read(&book),
        }
        take(book);
    }
}

fn after_a_choice(open: bool, send: bool) {
    while open {
        let book = make();
        match send {
            true => { take(book); }
            false => { read(&book); }
        }
        continue;
    }
}

fn no_second_jump(open: bool) {
    while open {
        continue;
        continue;
    }
}

fn after_a_jump(open: bool) {
    while open {
        let book = make();
        take(book);
        continue;
        read(&book);
    }
}

fn semicolon() {
    loop {
        continue;
    };
}

fn a_call_in_the_test(skip: bool) {
    while open() {
        if skip {
            continue;
        }
        break;
    }
}

fn nested_arms(skip: bool, stop: bool) {
    loop {
        let copy = make();
        if skip {
            let book = make();
            if stop {
                take(book);
                break;
            }
            continue;
        }
        take(copy);
    }
}

fn from_the_right(send: bool, stop: bool) {
    loop {
        match send {
            true => {
                if stop {
                    break;
                }
            }
            false => continue,
        }
        let book = make();
        take(book);
    }
}

fn both_jumps(skip: bool) {
    loop {
        if skip {
            continue
        } else {
            break
        }
    }
}

fn either_arm(skip: bool) {
    loop {
        match skip {
            true => continue,
            false => break,
        }
    }
}

fn last_statement(skip: bool, open: bool) {
    while open {
        let copy = make();
        if skip {
            take(copy);
            continue;
        }
        continue
    }
}

fn start_again() -> ! {
    loop {
        continue;
    }
}
