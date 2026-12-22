fn main() {
    let mut v = vec![1, 2, 3];
    let i = v.len();
    let x = if i < 5 { v.get_mut(i) } else { None };
    println!("{}", x.is_some());
    v.push(4);
    println!("{:?}", v);
}
