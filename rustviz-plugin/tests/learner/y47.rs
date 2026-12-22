fn main() {
    let mut v = vec![1, 2, 3];
    let some = v.len() > 2;
    let r = if some { v.first() } else { None };
    println!("{}", v.len());
    println!("{:?}", r);
    v.push(4);
}
