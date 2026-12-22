fn main() {
    let mut v = vec![1, 2, 3];
    let mut i = 0;
    let r = loop {
        if i == v.len() {
            break None;
        }
        if v[i] > 1 {
            break v.get_mut(i);
        }
        i += 1;
    };
    println!("done");
    if let Some(x) = r {
        *x = 0;
    }
    println!("{:?}", v);
}
