fn main() {
    let mut v = vec![1, 2, 3];
    let back = v.len() > 5;
    let it = if back { None } else { Some(v.iter_mut()) };
    println!("start");
    if let Some(items) = it {
        for x in items {
            *x += 1;
        }
    }
    println!("{:?}", v);
}
