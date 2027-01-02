fn read(book: &String) {}
fn touch(book: &mut String) {}

fn move_before_the_call(ready: bool) {
    while ready {
        let book = String::new();
        let r = &book;
        let next = book;
        read(r);
    }
}

fn use_after_the_body(ready: bool, mut first: String) {
    let mut r = &mut first;
    while ready {
        touch(r);
        let mut book = String::new();
        r = &mut book;
    }
    touch(r);
}
