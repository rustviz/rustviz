fn read(book: &String) {}
fn take(book: String) {}
fn make() -> String { String::new() }

fn next_call_needs_b(c: bool, a: String, mut b: String) {
    let mut r = &a;
    while c {
        read(r);
        r = &b;
        b = make();
    }
}

fn last_use_on_the_return(c: bool, a: String) {
    let r = &a;
    while c {
        read(r);
        take(a);
    }
}

fn borrow_of_a_local(c: bool, a: String) {
    let mut r = &a;
    while c {
        read(r);
        let local = make();
        r = &local;
    }
}

fn held_after_body(c: bool, a: String, mut b: String) {
    let mut r = &a;
    while c {
        r = &b;
        b = make();
    }
    read(r);
}
