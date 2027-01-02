fn read(p: &i32) {}
fn change(p: &mut i32) {}
fn take(book: String) {}
fn make() -> String { String::new() }

fn read_another_time(wait: bool, mut page: i32) {
    let p = &page;
    loop {
        match wait {
            true => {
                continue;
            }
            false => {
                read(p);
                break;
            }
        }
    }
    change(&mut page);
}

fn read_again_on_the_right(wait: bool, mut page: i32) {
    let p = &page;
    loop {
        match wait {
            true => {
                read(p);
                break;
            }
            false => {
                continue;
            }
        }
    }
    change(&mut page);
}

fn read_before_both_arms(wait: bool, page: i32) {
    let p = &page;
    loop {
        read(p);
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

fn pass_the_book(wait: bool, book: String) {
    loop {
        match wait {
            true => {
                continue;
            }
            false => {
                take(book);
                break;
            }
        }
    }
}

fn write_after_the_loop(wait: bool, book: String) {
    let copy: String;
    loop {
        match wait {
            true => {
                copy = book;
                break;
            }
            false => {
                continue;
            }
        }
    }
    take(copy);
}

fn write_the_next_page(skip: bool, mut page: i32) {
    let p = &mut page;
    loop {
        change(p);
        match skip {
            true => {
                continue;
            }
            false => {
                break;
            }
        }
    }
    change(p);
}

fn later_write(skip: bool, mut page: i32) {
    let p = &page;
    loop {
        match skip {
            true => {
                read(p);
                continue;
            }
            false => {
                page = 1;
                break;
            }
        }
    }
}

fn turn_to_a_new_page(skip: bool, mut book: String) {
    loop {
        match skip {
            true => {
                take(book);
                book = make();
                continue;
            }
            false => {
                break;
            }
        }
    }
    take(book);
}

fn already_returned(skip: bool, mut book: String) {
    loop {
        match skip {
            true => {
                book = make();
            }
            false => {
                continue;
            }
        }
    }
}

fn before_another_copy(wait: bool) {
    loop {
        match wait {
            true => {
                let copy = make();
                take(copy);
                continue;
            }
            false => {
                continue;
            }
        }
    }
}
