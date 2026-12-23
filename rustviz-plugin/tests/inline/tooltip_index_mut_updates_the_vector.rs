fn main() {
    let mut v = vec![1, 2, 3];
    let last = v.len() - 1;
    v[last] = v[0];
    let r = &v[1..];
    println!("{:?}", r);
}
