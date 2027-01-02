fn read(page: &i32) {}
fn change(page: &mut i32) {}
fn make() -> String { String::new() }
fn take(book: String) {}

fn choose_a_page(choose: bool, x: i32, y: i32) {
    let mut p = &x;
    loop {
        read(p);
        if choose {
            p = &y;
        } else {
            p = &x;
        }
    }
}

fn examine_a_book(lend: bool, mut book: String) {
    loop {
        if lend {
            take(book);
        }
        book = make();
    }
}

fn end_an_old_borrow(mut x: i32) {
    loop {
        let p = &x;
        read(p);
        x = 2;
    }
}

fn pass_to_a_call(page: &mut i32) {
    loop {
        change(page);
        read(page);
    }
}

fn first_choice(again: bool, page: i32, next: i32) {
    let r = if again { &page } else { &next };
    loop {
        read(r);
    }
}

fn no_next_read(mut x: i32) {
    let p = &x;
    loop {
        x = 1;
    }
}

fn empty_discard() -> ! {
    loop {
    };
}
