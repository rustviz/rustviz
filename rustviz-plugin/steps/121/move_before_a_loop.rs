fn take(book: String) {}

fn move_before_the_loop(open: bool, skip: bool, mut book: String) {
    take(book);
    while open {
        if skip {
            continue;
        }
        book = String::new();
    }
}

fn replace_on_either_path(send: bool, leave: bool, done: bool, mut book: String) {
    loop {
        if send {
            take(book);
            if leave {
                break;
            }
        }
        book = String::new();
        if done {
            break;
        }
    }
}

fn fresh_book_each_time(open: bool, send: bool, replace: bool) {
    while open {
        let mut book = String::new();
        if send {
            take(book);
        }
        if replace {
            book = String::new();
        }
    }
}

fn use_before_the_loop(open: bool, skip: bool, mut first: String, mut second: String) {
    let mut page = &mut first;
    let saved = page;
    let next = saved;
    while open {
        if skip {
            continue;
        }
        page = &mut second;
    }
}
