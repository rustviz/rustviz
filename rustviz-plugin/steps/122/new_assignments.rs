fn take(book: String) {}
fn read(page: &String) {}
fn check(ticket: String) -> bool { false }

fn choose_a_book(mut book: String, open: bool, a: bool, b: bool, c: bool, d: bool) {
    while open {
        if a {
            book = String::new();
        }
        if b {
            book = String::new();
        }
        if c {
            book = String::new();
        }
        if d {
            book = String::new();
        }
        book = String::new();
    }
    take(book);
}

fn keep_the_last_book(mut book: String, open: bool, choose: bool) {
    while open {
        let cover = String::new();
        if choose {
            book = String::new();
        } else {
            book = cover;
        }
        book = String::new();
    }
    take(book);
}

fn check_the_next_ticket(first: String, second: String, mut ticket: String, finish: bool, skip: bool, choose: bool) {
    let mut page = &first;
    while check(ticket) {
        ticket = String::new();
        if finish {
            break;
        } else {
            page = if choose { &first } else { &second };
        }
        if skip {
            let copy = page;
            read(copy);
            read(page);
            continue;
        }
        ticket = String::new();
        read(&second);
        let copy = &*page;
        read(copy);
    }
    read(page);
}
