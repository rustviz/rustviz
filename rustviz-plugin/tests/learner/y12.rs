fn pick(v: &mut Vec<String>, k: bool) -> &mut String {
    if k {
        return &mut v[0];
    }
    v.push(String::from("new"));
    let last = v.len() - 1;
    &mut v[last]
}
fn main() {
    let mut v = vec![String::from("a")];
    pick(&mut v, true).push('x');
    pick(&mut v, false).push('y');
    println!("{:?}", v);
}
