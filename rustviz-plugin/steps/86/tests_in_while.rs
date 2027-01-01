fn shelve(book: String) {}
fn new_book() -> String { String::new() }
fn is_open(book: &String) -> bool { true }
fn finish(book: String) -> bool { false }
fn read_page(page: &i32) {}

fn check_a_number(mut number: i32) {
    while let 1 = number {
        number = 0;
    }
}

fn check_a_page(mut page: i32) {
    let flag = &page;
    while let 1 = *flag {
        read_page(flag);
    }
    page = 2;
}

fn read_for_the_test(a: String, b: String) {
    let mut book = &a;
    while is_open(book) {
        book = &b;
    }
}

fn use_up_the_last_book(mut book: String) {
    while finish(book) {
        book = new_book();
    }
}

fn take_a_local(again: bool, mut book: String) {
    while again {
        let old_book = book;
        book = new_book();
    }
    shelve(book);
}

fn leave_on_the_shelf(again: bool, choose: bool) {
    let mut book: String;
    while again {
        book = new_book();
        if choose {
            shelve(book);
        }
    }
}

fn test_a_choice(again: bool, choose: bool, book: String) {
    while if choose { is_open(&book) } else { again } {
        let page = &book;
        is_open(page);
    }
}

fn test_a_block(mut number: i32) {
    while {
        let page = &number;
        read_page(page);
        number < 10
    } {
        number += 1;
    }
}

fn return_a_copy(again: bool, choose: bool, x: i32, y: i32) -> i32 {
    let mut page = &x;
    while again {
        if choose {
            page = &y;
        }
    }
    *page
}

fn replace_before_a_choice(again: bool, choose: bool, mut book: String) {
    while again {
        if choose {
            shelve(book);
            book = new_book();
        } else {
            book = new_book();
        }
    }
    shelve(book);
}

fn borrow_then_move(again: bool, choose: bool, mut book: String) {
    let mut r = &book;
    while again {
        if choose {
            is_open(r);
        } else {
            shelve(book);
            book = new_book();
        }
        r = &book;
    }
    shelve(book);
}

fn sometimes_released(again: bool, choose: bool, mut book: String) {
    let mut r = &book;
    while again {
        if choose {
            is_open(r);
            r = &book;
        }
    }
    shelve(book);
}
