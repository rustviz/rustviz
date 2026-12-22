fn main() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let n = a.len() + b.len();
    let r = match n {
        0 => &mut a,
        1 | 2 => &mut b,
        _ => panic!("too long"),
    };
    println!("matched");
    r.push('c');
    println!("{a} {b}");
}
