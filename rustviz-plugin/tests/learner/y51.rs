fn main() {
    let mut v = vec![1];
    let mut w = vec![2];
    let mut r = v.first_mut();
    if r.is_none() {
        r = w.first_mut();
    }
    println!("ready");
    if let Some(x) = r {
        *x = 3;
    }
    println!("{:?} {:?}", v, w);
}
