fn main() {
    let a = vec![1];
    let b = vec![2];
    let c = if a.len() > b.len() { &a } else { &b };
    println!("{:?}", c);
    let d = a;
    println!("{:?} {:?}", d, b);
}
