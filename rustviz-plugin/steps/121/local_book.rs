fn read(book: &String) {}
fn change(book: &mut String) {}

fn close_on_continue(first: String, skip: bool) {
    let mut page = &first;
    loop {
        if skip {
            let book = String::new();
            page = &book;
            read(page);
            continue;
        }
    }
}

fn replace_an_earlier_address(mut first: String, open: bool, skip: bool) {
    let mut page = &mut first;
    while open {
        page = &mut first;
        if skip {
            let mut book = String::new();
            page = &mut book;
            change(page);
            continue;
        }
    }
}

fn leave_the_book(mut first: String, open: bool, leave: bool) {
    let mut page = &mut first;
    while open {
        if leave {
            let mut book = String::new();
            page = &mut book;
            break;
        }
        change(page);
    }
    first = String::new();
}

fn two_ends(first: String, open: bool, skip: bool) {
    let mut page = &first;
    while open {
        let book = String::new();
        page = &book;
        if skip {
            continue;
        }
        read(page);
    }
}

fn move_or_lose(mut first: String, mut second: String, open: bool, skip: bool) {
    let mut page = &mut first;
    while open {
        page = &mut second;
        if skip {
            change(page);
            continue;
        }
        let saved = page;
        change(saved);
    }
    first = String::new();
}
