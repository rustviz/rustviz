fn check(number: &i32) {}
fn return_book(book: String) {}
fn next_book() -> String { String::new() }

fn choose_before_and_after(again: bool, catalog: bool, x: i32, y: i32) {
    let mut page = if catalog { &x } else { &y };
    while again {
        check(page);
        page = &x;
    }
    if catalog {
        check(page);
    } else {
        check(&y);
    }
}

fn choose_inside(again: bool, catalog: bool, x: i32, y: i32) {
    let mut page = &x;
    while again {
        check(page);
        page = if catalog { &x } else { &y };
    }
}

fn sometimes_move(again: bool, lend: bool, mut book: String) {
    while again {
        book = next_book();
        if lend {
            return_book(book);
        }
    }
}

fn replace_after_iterations(again: bool, mut book: String) {
    while again {
        book = next_book();
        return_book(book);
    }
    book = next_book();
}

fn replace_a_local(again: bool, lend: bool) {
    while again {
        let book = next_book();
        if lend {
            return_book(book);
        }
    }
}

fn choose_during_a_visit(again: bool, kind: i32, mut book: String) {
    while again {
        match kind {
            0 => return_book(book),
            _ => {}
        }
        book = next_book();
    }
}

fn assign_if_shelved(again: bool, shelved: bool, mut book: String) {
    while again {
        if shelved {
            book = next_book();
        }
        return_book(next_book());
    }
}

fn read_the_test(mut again: bool) {
    while !again {
        again = true;
    }
}

fn no_arguments() {
    while false {
    }
}

fn assign_once(again: bool) {
    let book: String;
    while again {
    }
}

fn assign_a_local(again: bool) {
    while again {
        let book: String;
    }
}

fn count_pages(mut page: i32) {
    while page < 10 {
        page += 1;
    }
}

fn reborrow_each_time(again: bool, mut x: i32) {
    let mut r = &mut x;
    while again {
        *r += 1;
        r = &mut *r;
    }
    *r = 3;
}
