struct Cursor<'a> { slice: &'a str }
fn f(mut first: String, second: String) {
    let mut cur = Cursor { slice: &first };
    for i in 0..2 {
        let _ = cur.slice.len();
        if i == 0 {
            cur.slice = &second;
        }
    }
    first.push('!');
}
