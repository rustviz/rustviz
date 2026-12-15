enum Code {
    Plain(u32),
    Detail(String),
}
fn main() {
    let seen;
    {
        let input = Code::Detail(String::from("ok"));
        let saved = input;
        let other = Code::Plain(7);
        seen = match (&saved, &other) {
            (Code::Detail(s), Code::Plain(i)) => (s.len(), *i),
            _ => (0, 0),
        };
    }
    assert_eq!(seen, (2, 7));
}
