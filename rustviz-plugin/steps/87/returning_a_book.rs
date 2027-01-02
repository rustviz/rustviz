fn make() -> String { String::new() }
fn take(book: String) {}
fn read(book: &String) {}
fn ready(book: &String) -> bool { false }

fn book_on_loan(mut book: String, closed: bool, missing: bool) {
    loop {
        if closed {
            break;
        }
        if missing {
            book = make();
            continue;
        }
        read(&book);
        take(book);
        book = make();
    }
    take(book);
}

fn supply_one_book(book: String, wait: bool) {
    let copy: String;
    loop {
        if wait {
            continue;
        }
        copy = book;
        break;
    }
    take(copy);
}

fn before_giving_it_back(again: bool, wait: bool, mut book: String) {
    while again {
        book = make();
        if wait {
            continue;
        }
        take(book);
    }
}

fn two_shelves(open: bool, select: bool, wait: bool, book: String) {
    while open {
        let copy = if select { make() } else { make() };
        if wait {
            continue;
        }
        read(&copy);
    }
    take(book);
}

fn close_the_library(mut book: String, again: bool, finished: bool) {
    loop {
        let cover = make();
        if again {
            let label = make();
            take(book);
            book = make();
            continue;
        }
        if finished {
            take(cover);
            break;
        }
        println!("{cover}");
    }
    read(&book);
}

fn once_around_the_room(wait: bool) {
    let mut book = make();
    while ready(&book) {
        let copy = make();
        take(book);
        if wait {
            book = copy;
            continue;
        }
        book = make();
        read(&copy);
    }
    take(book);
}

fn close_a_pair(wait: bool) {
    loop {
        let pair = (make(), make());
        if wait {
            continue;
        }
        break;
    }
}

fn show_a_copy(open: bool, show: bool) {
    while open {
        let copy = make();
        if show {
            println!("{copy}");
            continue;
        }
        take(copy);
    }
}

fn new_label(wait: bool, book: String) {
    loop {
        let label: String;
        if wait {
            continue;
        }
        label = make();
        take(label);
        break;
    }
    take(book);
}

fn change_the_title(wait: bool, mut book: String) {
    loop {
        read(&book);
        if wait {
            book = make();
            continue;
        }
        break;
    }
    take(book);
}

fn replace_or_lend(open: bool, replace: bool, mut book: String) {
    while open {
        if replace {
            book = make();
            continue;
        }
        take(book);
        book = make();
    }
    read(&book);
}
