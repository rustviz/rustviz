fn make() -> String { String::new() }
fn take(x: String) {}

fn detached_semicolon(c: bool, mut s: String) {
    ; ;
    while
        c
    { ;
        s =
            make()
        ;
        /* here
           the line is still a comment */
        take(
            s,
        )
        ;
    }
    ;
    ;
}

fn one_line(ready: bool, mut book: String) { while ready { take(book); book = make(); } }
fn same_row(c: bool, mut s: String) { while c {} } fn neighbor() {}

fn names(r#type: bool, mut 本: String) {
    while r#type { /* 📖 */ 本 = crate::
        make();
        take(本);
    };
}
