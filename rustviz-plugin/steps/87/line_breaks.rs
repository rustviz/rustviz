fn make() -> String { String::new() }
fn take(book: String) {}

fn replace_at_each_visit(ready: bool, mut book: String) {
    ;
    loop
    {
        ;
        book = make()
        ;
        take(
            book,
        );
    }
    /* This line
       is a comment. */
    ;
    ;
}

fn empty_on_one_line(c: bool, mut s: String) { loop {} }
fn same_line(c: bool, mut s: String) { loop { take(s); s = make(); }; } fn neighbor() {}

fn whole_book(r#type: bool, mut 本: String) {
    loop { take(本);
        本 = crate::make();
    }
}

fn named(c: bool, mut s: String) { 'again: loop {} }
fn grouped(c: bool, mut s: String) { (loop {}); }
fn no_semicolon(c: bool, mut s: String) { loop { s = make() } }

fn replace_once(mut s: String) {
    loop {
        s = make();
    }
}

fn replace_twice(mut s: String) {
    loop {
        s = make();
        s = make();
    }
}
