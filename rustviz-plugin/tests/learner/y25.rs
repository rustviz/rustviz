fn main() {
    let mut v = vec![1, 2, 3];
    let n = v.len();
    let r = match n {
        0 => None,
        1 => v.first_mut(),
        _ => v.last_mut(),
    };
    println!("matched");
    if let Some(x) = r {
        *x = 7;
    }
    println!("{:?}", v);
}
