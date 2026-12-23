fn main() {
    let mut v = vec![1, 2];
    let last = &v[1];
    println!("{last}");
    v.push(v.len());
    println!("{}", v.len());
}
