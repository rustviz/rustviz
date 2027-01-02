fn read(book: &String) {}
fn take(book: Book) {}
fn make() -> String { String::new() }
struct Book(String);

fn replace_once() {
    let mut book = Book(make());
    book = Book(make());
    take(book);
}

fn replace_before_a_while(ready: bool) {
    let mut book = Book(make());
    book = Book(make());
    while ready {
    }
    take(book);
}

fn replace_then_give_away() {
    let mut book = Book(make());
    loop {
        book = Book(make());
        take(book);
    }
}

fn close_two_locals() {
    loop {
        let first = make();
        let second = make();
        read(&second);
    }
}

fn close_at_each_scope(ready: bool, lend: bool) {
    loop {
        let first = make();
        if ready {
            let second = make();
            let third = make();
            if lend {
                read(&second);
            }
            read(&third);
        }
        read(&first);
    }
}

fn leave_empty(ready: bool) {
    loop {
        let book;
        if ready {
            book = Book(make());
        }
    }
}

fn replace_after_a_move(ready: bool, send: bool) {
    let mut book = Book(make());
    loop {
        if ready {
            if send {
                take(book);
            }
        }
        book = Book(make());
    }
}

fn take_then_replace() {
    let mut book = Book(make());
    loop {
        take(book);
        book = Book(make());
    }
}
