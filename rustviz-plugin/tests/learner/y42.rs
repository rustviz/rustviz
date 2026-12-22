fn main() {
    let mut v = vec![1, 2, 3];
    let mut it = v.iter_mut();
    let first = it.next();
    println!("got one");
    if let Some(x) = first {
        *x = 9;
    }
    println!("{:?}", v);
}
