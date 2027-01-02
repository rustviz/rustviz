fn replace_a_book(now: bool, mut book: String, other: String) {
    let p = &mut book;
    let old = &*p;
    if now {
        *p = (
            other
        );
    }
    let kept = book;
}
