fn read(book: &String) {}
fn open(book: &String) -> bool { true }

fn use_on_each_way(ready: bool, book: String) {
    let r = &book;
    loop {
        if ready { read(r); } else { read(r); }
    }
}

fn test_and_body(book: String) {
    let r = &book;
    while open(r) { read(r); }
}

fn an_earlier_value(ready: bool, first: String, second: String) {
    let mut r = &first;
    loop {
        if ready {
            r = &second;
        }
        read(r);
        r = &first;
    }
}

fn two_reads(book: String) {
    let r = &book;
    loop {
        read(r); read(r);
    }
}

fn several_uses(book: String, ready: bool) {
    let r = &book;
    loop {
        read(r);
        read(r);
        if ready {
            read(r);
        }
    }
}
