fn read(book: &String) {}
fn take(book: String) {}
fn make() -> String { String::new() }

fn read_in_the_next_iteration(again: bool, a: String, b: String) {
    let mut r = &a;
    while again {
        read(r);
        r = &b;
    }
}

fn read_after_the_loop(again: bool, a: String, b: String) {
    let mut r = &a;
    while again {
        r = &b;
    }
    read(r);
}

fn borrow_ends_in_loop(again: bool, mut a: String) {
    while again {
        let r = &a;
        read(r);
        a = make();
    }
    take(a);
}

fn replaced_before_use(again: bool, mut a: String, b: String) {
    let mut r = &a;
    while again {
        a = make();
        r = &b;
        read(r);
    }
    take(a);
}

fn use_in_each_iteration(again: bool, a: String) {
    let r = &a;
    while again {
        read(r);
    }
    take(a);
}

fn choose_next_book(again: bool, first: bool, a: String, b: String) {
    let mut r = &a;
    while again {
        read(r);
        if first {
            r = &a;
        } else {
            r = &b;
        }
    }
}

fn read_only_on_one_arm(again: bool, inside: bool, a: String, b: String) {
    let mut r = &a;
    while again {
        if inside { read(r); }
        r = &b;
    }
}

fn shift_three_books(again: bool, a: String, b: String, c: String, d: String) {
    let mut p = &a;
    let mut q = &b;
    let mut r = &c;
    while again {
        read(p);
        p = q;
        q = r;
        r = &d;
    }
}

fn change_the_condition(mut again: bool, mut a: String) {
    while again {
        take(a);
        a = make();
        again = false;
    }
    take(a);
}

fn keep_the_binding(again: bool, a: String, b: String) -> String {
    let mut s = a;
    while again {
        let book = s;
        s = book;
    }
    s
}
