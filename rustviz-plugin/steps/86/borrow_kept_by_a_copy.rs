fn show_page(page: &i32) {}

fn keep_the_first_copy(again: bool, x: i32, mut y: i32) {
    let mut r = &x;
    let p = r;
    while again {
        r = &y;
        r = p;
        show_page(p);
    }
    y = 1;
}

fn keep_a_copy_until_the_end(again: bool, x: i32, mut y: i32) {
    let mut r = &x;
    let p = r;
    while again {
        r = &y;
        r = p;
    }
    show_page(p);
    y = 1;
}

fn end_before_the_new_borrow(again: bool, x: i32, mut y: i32) {
    let mut r = &x;
    let p = r;
    show_page(p);
    while again {
        r = &y;
        r = &x;
        show_page(r);
        y = 1;
    }
}

fn keep_two_addresses(again: bool, choose: bool, x: i32, mut y: i32) {
    let mut r = &x;
    let mut p = r;
    while again {
        r = &y;
        if choose {
            p = r;
        }
        r = &x;
        show_page(p);
    }
    y = 2;
}
