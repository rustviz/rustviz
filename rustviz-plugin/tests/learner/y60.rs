fn main() {
    let mut v = vec![1, 2];
    v.push(v.len());
    let grow = v.len() > 2;
    if grow {
        v.push(v[0]);
    }
    let r = if grow { v.iter_mut().max() } else { None };
    println!("max");
    if let Some(x) = r {
        *x = 0;
    }
    println!("{:?}", v);
}
