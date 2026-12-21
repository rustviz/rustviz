include!("exercise.inc");
fn change(s: &mut Option<String>) -> Option<String> {
    std::mem::replace(s, Some(String::new()))
}
fn main() {
    let mut data = [vec![3], vec![1]];
    let mut x = None;
    for item in &mut data {
        let value = change(&mut x);
        exercise(value.is_none(), item, value);
    }
    assert_eq!(data, [vec![3, 5], vec![1, 5]]);
}
