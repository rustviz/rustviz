fn read(page: &String) {}

fn change_before_the_loop(mut book: String, open: bool) {
    let page = &book;
    read(page);
    book = String::new();
    while open {
        read(&book);
    }
}

fn change_on_the_way_out(mut book: String, finish: bool) {
    let page = &book;
    read(page);
    loop {
        if finish {
            book = String::new();
            break;
        }
        read(&book);
    }
    read(&book);
}

fn change_before_going_round_again(mut book: String, open: bool) {
    let page = &book;
    read(page);
    while open {
        book = String::new();
    }
}

fn two_different_assignments(mut book: String, open: bool, skip: bool) {
    let page = &book;
    read(page);
    while open {
        if skip {
            book = String::new();
            continue;
        }
        book = String::new();
    }
}
