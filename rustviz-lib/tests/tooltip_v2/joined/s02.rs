struct S { a: String, b: String }
fn get(s: &mut S, k: bool) -> &mut String {
    if k { return pick(&mut s.a); }
    s.b.push('y');
    pick(&mut s.a)
}
fn pick(x: &mut String) -> &mut String { x }
fn main() {
    let mut s = S { a: String::new(), b: String::new() };
    get(&mut s, true).push('a');
    println!("{} {}", s.a, s.b);
}
