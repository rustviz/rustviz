fn main() {
    let mut v = vec![1, 2, 3];
    let first = v.len() > 2;
    let x = if first {
        v.first_mut()
    } else {
        v.last_mut()
    };
    if let Some(n) = x {
        *n = 10;
    }
    println!("{:?}", v);
}
