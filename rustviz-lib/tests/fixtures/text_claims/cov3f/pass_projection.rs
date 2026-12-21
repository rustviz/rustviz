fn use_pair(mut a: ([(i32, i32); 1], i32)) -> i32 {
    let mut v: Vec<&i32> = Vec::new();
    v.push(&mut a.0[0].0);
    a.0[0].1 = 8;
    assert_eq!(a.0[0].1, 8);
    *v[0]
}
fn main() {
    assert_eq!(use_pair(([(11, 7)], 3)), 11);
}
