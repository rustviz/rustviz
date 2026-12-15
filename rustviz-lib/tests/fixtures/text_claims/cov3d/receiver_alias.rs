fn change(a: &mut Vec<usize>) {
    a.push(
        a.len()
    );
}
fn main() {
    let mut values = vec![4];
    change(&mut values);
    assert_eq!(values, [4, 1]);
}
