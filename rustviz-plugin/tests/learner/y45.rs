fn main() {
    let mut v = vec![1, 2, 3];
    while let Some(x) = v.last_mut() {
        *x -= 1;
        if *x > 0 {
            continue;
        }
        v.pop();
    }
    println!("{:?}", v);
}
