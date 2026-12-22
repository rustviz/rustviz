fn main() {
    let mut v = vec![1, 2, 3];
    let n = v.len();
    let r = if n > 5 {
        None
    } else if n > 2 {
        v.get_mut(2)
    } else {
        v.get_mut(0)
    };
    println!("chosen");
    if let Some(x) = r {
        *x = 0;
    }
    println!("{:?}", v);
}
