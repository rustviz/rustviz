// Two lenders and a projected write.
struct Cursor<'a> {
    slice: &'a str,
}

fn main() {
    let mut first = String::from("one");
    let second = String::from("two");
    let mut cur = Cursor { slice: &first };
    for i in 0..2 {
        let _ = cur.slice.len();
        if i == 0 {
            cur.slice = &second;
        }
    }
    first.push('!');
}
