fn grow(v: &mut Vec<i32>, k: bool) -> usize {
    if k {
        let r = v.first_mut();
        if let Some(x) = r {
            *x += 1;
        }
        return v.len();
    }
    let last = v.last_mut();
    println!("{}", last.is_some());
    v.len()
}
fn main() {
    let mut v = vec![1];
    println!("{} {}", grow(&mut v, true), grow(&mut v, false));
}
