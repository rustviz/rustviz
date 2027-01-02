fn read(p: &i32) {}
fn change(p: &mut i32) {}
fn ready(p: &i32) -> bool { false }

fn reference_on_a_later_visit(skip: bool, x: i32, y: i32, z: i32) {
    let mut q = &y;
    let mut r = &x;
    loop {
        read(r);
        r = q;
        if skip {
            continue;
        }
        q = &z;
    }
}

fn change_the_page(skip: bool, mut page: i32) {
    let mut p = &mut page;
    loop {
        change(p);
        if skip {
            p = &mut *p;
            continue;
        }
        break;
    }
    change(p);
}

fn borrow_once(again: bool, skip: bool, mut page: i32) {
    let p = &mut page;
    while again {
        change(p);
        if skip {
            continue;
        }
        read(p);
    }
    change(p);
}

fn choose_a_reference(skip: bool, left: bool, x: i32, y: i32) {
    let mut p = &x;
    loop {
        read(p);
        if skip {
            p = if left { &x } else { &y };
            continue;
        }
        break;
    }
    read(p);
}

fn move_the_reference(skip: bool, mut x: i32, mut y: i32) {
    let mut r = &mut x;
    loop {
        let p = r;
        change(p);
        if skip {
            r = &mut y;
            continue;
        }
        break;
    }
    change(&mut x);
}

fn copied_reference(skip: bool, x: i32, y: i32) {
    let mut p = &x;
    let q = p;
    while ready(p) {
        if skip {
            p = q;
            continue;
        }
        p = &y;
    }
    read(q);
}

fn change_on_one_arm(skip: bool, mut page: i32) {
    let p = &page;
    loop {
        if skip {
            read(p);
            continue;
        }
        page = 10;
        break;
    }
}

fn read_before_leaving(skip: bool, mut page: i32) {
    let p = &page;
    loop {
        if skip {
            continue;
        }
        read(p);
        break;
    }
    page = 12;
}

fn reborrow_each_time(skip: bool, mut page: i32) {
    let mut p = &mut page;
    loop {
        *p += 1;
        if skip {
            p = &mut *p;
            continue;
        }
        break;
    }
    *p = 3;
}

fn edit_the_list(open: bool, add: bool, mut pages: Vec<i32>) {
    while open {
        let page = &pages;
        if add {
            println!("{page:?}");
            pages.push(2);
            continue;
        }
        pages.push(1);
    }
}

fn new_borrow_on_each_arm(skip: bool, mut x: i32, mut y: i32) {
    let mut p = &mut x;
    loop {
        change(p);
        if skip {
            p = &mut y;
            continue;
        }
        p = &mut x;
    }
}
