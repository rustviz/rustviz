fn first(v: &mut Vec<i32>) -> Option<i32> {
    let x = v.first_mut()?;
    *x += 1;
    let y = *x;
    v.push(y);
    Some(y)
}
fn main() {
    let mut v = vec![1];
    println!("{:?} {:?}", first(&mut v), v);
}
