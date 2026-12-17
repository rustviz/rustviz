fn longest<'a>(v: &'a mut Vec<String>, k: usize) -> &'a mut String {
    if v.len() <= k {
        v.push(String::new());
    }
    let i = v.len() - 1;
    &mut v[i]
}
fn main() {
    let mut v = vec![String::from("a")];
    let r = longest(&mut v, 4);
    r.push('z');
    v.push(String::from("b"));
}
