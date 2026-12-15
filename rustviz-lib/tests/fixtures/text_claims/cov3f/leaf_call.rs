struct Pair {
    a: String,
    b: String,
}
fn count(v: &Vec<String>) -> usize {
    v.len()
}
fn probe(y: Option<String>) -> usize {
    let pair = Pair {
        a: String::from("left"),
        b: String::from("right"),
    };
    let values = vec![String::from("a"), String::from("b")];
    let r = &values;

    let mut n = count(r);
    if let Some(s) = y {
        n += s.len();
        drop(s);
    }
    assert_eq!(pair.a.len(), 4);
    n
}
fn main() {
    assert_eq!(probe(None), 2);
    assert_eq!(probe(Some(String::from("x"))), 3);
}
