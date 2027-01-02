fn read(book: &String) {}
fn compare(first: &String, second: &String) {}
fn current(book: &String) -> &String { book }

fn match_at_the_end(book: String, choose: bool) {
    let page = &book;
    loop {
        match choose {
            true => {
                read(page);
            }
            false => {}
        }
    }
}

fn both_arms_read(first: String, second: String, choose: bool, open: bool) {
    let mut page = &first;
    loop {
        match choose {
            true => {
                compare(current(page), if open { &first } else { &second });
                page = &second;
            }
            false => {
                read(page);
            }
        }
    }
}

fn the_next_assignment(first: String, mut second: String, open: bool, skip: bool) {
    let mut page = &first;
    while open {
        page = &second;
        read(page);
        match skip {
            true => {
                second = String::new();
                continue;
            }
            false => {
                page = current(&first);
            }
        }
        read(page);
    }
}
