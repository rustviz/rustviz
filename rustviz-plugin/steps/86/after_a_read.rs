fn read(numbers: &Vec<i32>) {}
fn read_book(book: &String) {}
fn touch(book: &mut String) {}
fn check(ticket: String) -> bool { false }
fn read_page(page: &i32) {}
fn change(page: &mut i32) {}

fn push_after_a_read(ready: bool) {
    let mut numbers = Vec::new();
    while ready {
        let r = &numbers;
        read(r);
        numbers.push(1);
    }
    read(&numbers);
}

fn touch_after_a_read(ready: bool, r: &mut String) {
    while ready {
        let p = &*r;
        read_book(p);
        touch(r);
    }
}

fn read_then_extend(ready: bool, r: &mut String) {
    while ready {
        let p = &*r;
        read_book(p);
        r.push_str("x");
    }
}

fn change_after_a_read(ready: bool, r: &mut i32) {
    while ready {
        let p = &*r;
        read_page(p);
        change(r);
    }
    change(r);
}

fn keep_the_address_outside(ready: bool, r: &mut String) {
    let mut p = &*r;
    while ready {
        p = &*r;
        read_book(p);
        touch(r);
    }
    touch(r);
}

fn take_a_ticket() {
    let first = String::new();
    let second = String::new();
    let mut r = &first;
    let mut ticket = String::new();
    while check(ticket) {
        read_book(r);
        ticket = String::new();
        r = &second;
    }
}

fn read_after_the_test() {
    let first = String::new();
    let second = String::new();
    let mut r = &first;
    let mut ticket = String::new();
    while check(ticket) {
        ticket = String::new();
        r = &second;
    }
    read_book(r);
}

fn read_before_and_after() {
    let first = String::new();
    let second = String::new();
    let mut r = &first;
    let mut ticket = String::new();
    while check(ticket) {
        read_book(r);
        ticket = String::new();
        r = &second;
    }
    read_book(r);
}
