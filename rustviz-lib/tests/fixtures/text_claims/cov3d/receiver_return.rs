fn append(data: &mut Vec<usize>, stop: bool) {
    data.push(
        if stop { return } else { data.len() }
    );
}
fn main() {
    let mut v = vec![];
    append(&mut v, true);
    assert!(v.is_empty());
    append(&mut v, false);
    assert_eq!(v, [0]);
}
