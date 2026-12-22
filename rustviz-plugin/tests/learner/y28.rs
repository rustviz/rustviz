fn main() {
    let mut v = vec![1, 2, 3];
    let mut i = 0;
    let r = loop {
        if v[i] > 1 {
            break &mut v[i];
        }
        i += 1;
    };
    println!("found");
    *r = 0;
    println!("{:?}", v);
}
