fn look(book: &i32) {}
fn change(book: &mut i32) {}

fn assign_too_soon(again: bool, mut x: i32, y: i32) {
    let mut r = &x;
    while again {
        let p = r;
        r = &y;
        look(p);
        x = 1;
    }
}

fn use_before_a_write(again: bool, mut x: i32) {
    let r = &x;
    while again {
        look(r);
        x = 1;
    }
}

fn borrow_before_reading(again: bool, x: i32, mut y: i32) {
    let mut r = &x;
    while again {
        change(&mut y);
        look(r);
        r = &y;
    }
}

fn read_before_initializing(again: bool, x: i32) {
    let mut r;
    while again {
        look(r);
        r = &x;
    }
}
