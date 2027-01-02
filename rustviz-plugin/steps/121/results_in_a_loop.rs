fn read(book: &String) {}
fn current(book: &String) -> &String { book }
fn select<'a>(first: &'a String, second: &'a String) -> &'a String { first }
fn compare(first: &String, second: &String) {}

fn saved_before_the_test(book: String, open: bool) {
    let page = current(&book);
    while open {
        read(page);
    }
}

fn use_a_saved_result(first: String, second: String, finish: bool) {
    let mut page = select(&first, &second);
    read(page);
    loop {
        page = &first;
        if finish {
            break;
        }
        read(page);
    }
}

fn waiting_for_the_choice(first: String, second: String, skip: bool, choose: bool) {
    let mut page = &first;
    loop {
        read(page);
        if skip {
            compare(current(page), if choose { &first } else { &second });
            continue;
        }
        page = current(&second);
    }
}

fn after_a_choice(first: String, second: String, skip: bool, open: bool) {
    let mut page = current(&second);
    while open {
        read(page);
        page = current(&first);
        if skip {
            continue;
        }
        read(page);
    }
    read(page);
}
