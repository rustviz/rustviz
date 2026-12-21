fn show(item: &mut String) {
    let n = item.len();
    item.push('z');
    assert_eq!(item.len(), n + 1);
}
fn main() {
    let mut x = String::new();
    show(&mut x);
}
