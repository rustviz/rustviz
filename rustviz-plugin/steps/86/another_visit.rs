fn touch(book: &mut String) {}
fn read(book: &String) {}
fn see(values: &Vec<i32>) {}
fn check(book: String) -> bool { false }

fn exchange_addresses(ready: bool, mut a: String, mut b: String) {
    let mut r = &mut a;
    let mut q = &mut b;
    while ready {
        let previous = r;
        r = q;
        q = previous;
        touch(q);
    }
    touch(r);
}

fn borrow_the_same_book(ready: bool, mut book: String) {
    let mut r = &mut book;
    while ready {
        let holder = r;
        touch(holder);
        r = &mut book;
    }
    touch(r);
}

fn renew_an_outer_pointer(ready: bool, mut a: String, mut b: String) {
    let mut r = &mut a;
    let mut old;
    while ready {
        old = r;
        touch(old);
        r = &mut b;
    }
    touch(r);
}

fn choose_an_address(ready: bool, choose: bool, mut a: String, mut b: String) {
    let mut r = &mut a;
    while ready {
        let holder = r;
        touch(holder);
        if choose {
            r = &mut a;
        } else {
            r = &mut b;
        }
    }
    touch(r);
}

fn change_in_one_arm(ready: bool, choose: bool, mut book: String) {
    let mut r = &book;
    while ready {
        read(r);
        if choose {
            let m = &mut book;
            touch(m);
            r = &book;
        }
    }
    read(r);
}

fn read_before_writing(ready: bool, r: &mut String) {
    let mut p = &*r;
    read(p);
    touch(r);
    while ready {
        p = &*r;
        read(p);
        touch(
            r,
        );
    }
}

fn read_before_the_loop(ready: bool) {
    let mut v = Vec::new();
    let first = &v;
    see(first);
    v.push(
        1,
    );
    while ready {
        v.push(2);
    }
    see(&v);
}

fn after_a_test_changes_the_book(ready: bool, mut v: String) {
    while {
        let borrowed = &v;
        read(borrowed);
        v.push_str(" more");
        ready
    } {
        read(&v);
    }
}

fn take_then_choose(ready: bool, mut ticket: String, mut r: &String) {
    while check(ticket) {
        read(r);
        if ready {
            ticket = String::new();
        } else {
            ticket = String::from("green");
        }
    }
}
