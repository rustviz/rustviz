fn get(v: &mut Vec<i32>, i: usize) -> Option<&mut i32> {
    if i >= v.len() {
        return None;
    }
    let slot = &mut v[i];
    *slot += 1;
    Some(slot)
}
fn main() {
    let mut v = vec![1, 2];
    if let Some(x) = get(&mut v, 1) {
        *x = 9;
    }
    println!("{:?}", v);
}
