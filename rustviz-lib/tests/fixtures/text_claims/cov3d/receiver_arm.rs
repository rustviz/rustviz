fn choose(yes: bool) -> Vec<i32> {
    let mut data = vec![3, 1];
    if yes {
        data.sort_by_key(|x| {
            *x
        });
    } else {
        data.push(
            7
        );
    }
    data
}
fn main() {
    assert_eq!(choose(true), [1, 3]);
    assert_eq!(choose(false), [3, 1, 7]);
}
