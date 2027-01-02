fn read(book: &String) {}
fn take(book: String) {}
fn ready(book: &String) -> bool { false }
fn make() -> String { String::new() }

fn read_on_either_way(open: bool, a: String, b: String) {
    let mut r = &a;
    while open {
        read(r);
        r = &b;
    }
    read(r);
}

fn read_on_every_visit(book: String) {
    let r = &book;
    loop {
        read(r);
    }
}

fn read_sometimes(open: bool, book: String) {
    let r = &book;
    loop {
        if open {
            read(r);
        }
    }
}

fn read_in_the_test(first: String, next: String) {
    let mut r = &first;
    while ready(r) {
        r = &next;
    }
}

fn a_new_move(open: bool, book: String) {
    while open {
    }
}

fn take_a_replacement(open: bool, mut book: String) {
    while open {
        take(book);
        book = make();
    }
}

fn read_a_replacement(open: bool, mut book: String) {
    while open {
        read(&book);
        book = make();
    }
}

fn one_of_two_books(open: bool, choose: bool, first: String, second: String) {
    let mut r = &first;
    while open {
        read(r);
        if choose {
            r = &second;
        }
    }
}

fn two_copies(first: String, second: String, ready: bool) {
    let r = &first;
    let q = &second;
    loop {
        read(r);
        if ready {
            read(q);
        }
    }
}

fn use_a_copy_or_the_original(open: bool, book: String) {
    let p = &book;
    let q = p;
    loop {
        if open {
            read(p);
        } else {
            read(q);
        }
    }
}
