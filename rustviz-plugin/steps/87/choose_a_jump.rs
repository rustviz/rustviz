fn make() -> String { String::new() }
fn take(book: String) {}
fn read(book: &String) {}

fn skip_page_five(mut page: i32) {
    while page < 10 {
        page += 1;
        if page == 5 {
            continue;
        }
        println!("{page}");
    }
}

fn right_arm(wait: bool) {
    loop {
        match wait {
            true => break,
            false => continue,
        }
    }
}

fn both_arms(wait: bool) {
    loop {
        match wait {
            true => continue,
            false => continue,
        }
    }
}

fn return_from_a_match(wait: bool) {
    loop {
        match wait {
            true => {
                continue;
            }
            false => {
                break;
            }
        }
    }
}

fn two_continues(wait: bool) {
    loop {
        match wait {
            true => {
                continue;
            }
            false => {
                continue;
            }
        }
    }
}

fn after_a_match(open: bool, wait: bool) {
    while open {
        match wait {
            true => { continue; }
            false => { break; }
        }
    }
}

fn three_ways(kind: i32) {
    loop {
        match kind {
            1 => continue,
            2 => continue,
            _ => break,
        }
    }
}

fn a_book_on_each_shelf(kind: i32) {
    loop {
        let book = make();
        match kind {
            1 => {
                take(book);
                continue;
            }
            2 => continue,
            _ => break,
        }
    }
}

fn see_the_whole_loop(wait: bool, stop: bool, again: bool) {
    while again {
        if wait {
            continue;
        }
        if stop {
            break;
        }
        if again {
            continue;
        }
        let book = make();
        take(book);
    }
}

fn test_a_page(open: bool, x: Option<i32>) {
    while open {
        if let None = x {
            continue;
        }
        break;
    }
}

fn take_turns(open: bool, wait: bool, stop: bool, book: String) {
    while open {
        if wait {
            if stop {
                break;
            } else {
                continue;
            }
        }
        read(&book);
    }
    take(book);
}

fn three_departures(wait: bool, stop: bool, rest: bool) {
    loop {
        let label = make();
        if wait {
            continue;
        }
        if stop {
            continue;
        }
        if rest {
            continue;
        }
        take(label);
    }
}
