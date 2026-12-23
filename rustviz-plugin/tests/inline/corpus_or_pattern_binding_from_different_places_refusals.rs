fn main() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let t = (Some(&mut a), Some(&mut b));
    match t {
        (Some(x), _) | (_, Some(x)) => x.push('!'),
        _ => {}
    }
}
