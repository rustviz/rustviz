fn main() {
    let mut v = vec![1];
    let r = match v.len() {
        0 => &v[..],
        n => { v.push(n as i32); &v[1..] }
    };
    println!("{:?}", r);
}
