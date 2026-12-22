fn main() {
    let mut v = vec![1, 2, 3, 4];
    let wide = v.len() > 3;
    let (a, b) = if wide { v.split_at_mut(2) } else { v.split_at_mut(1) };
    a[0] = b[0];
    b[0] = 9;
    println!("{:?}", v);
}
