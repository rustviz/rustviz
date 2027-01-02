fn look(book: &i32) {}
fn change(book: &mut i32) {}
fn ask(book: &i32) -> bool { true }

fn keep_both_borrows(again: bool, mut x: i32, mut y: i32) {
    let mut r = &x;
    while again {
        let p = r;
        r = &y;
        look(p);
    }
    x = 1;
    y = 2;
}

fn release_before_assigning(again: bool, mut x: i32, mut y: i32) {
    let mut r = &x;
    while again {
        let p = r;
        look(p);
        r = &y;
        x = 1;
    }
}

fn borrow_over_a_write(again: bool, mut x: i32) {
    let r = &x;
    while again {
        x = 1;
    }
}

fn unused_reference_in_the_body(again: bool, mut x: i32) {
    while again {
        let r = &x;
        x = 1;
    }
}

fn overwrite_a_reference(again: bool, x: i32) {
    let mut r;
    while again {
        let _ = r;
        r = &x;
    }
}

fn reborrow_for_calls(again: bool, r: &mut i32) {
    while again {
        change(r);
    }
    change(r);
}

fn reborrow_in_the_body(again: bool, mut x: i32) {
    let r = &mut x;
    while again {
        let p = &mut *r;
        *p = 2;
        look(r);
    }
    *r = 1;
}

fn borrow_for_the_test(mut x: i32) {
    while ask(&x) {
        x = 2;
    }
    x = 1;
}

fn print_during_a_borrow(again: bool, mut x: i32) {
    let r = &x;
    while again {
        println!("{}", r);
    }
    x = 1;
}

fn two_uses(again: bool, choose: bool, mut x: i32, mut y: i32) {
    let mut r = &x;
    while again {
        if choose {
            look(r);
            r = &y;
        } else {
            r = &x;
        }
    }
    look(r);
}
