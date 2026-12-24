// Implicit conversions, explicit operators, a function value and a closure.
fn read(x: &str) -> usize { x.len() }

fn main() {
    let s = String::from(" a ");
    let n = s.trim().len();
    let m = read(&s);
    let text: &str = &format!("{} {}", n, m);
    let mut v = vec![1, 2];
    let mut it = v.iter_mut();
    if let Some(x) = it.next() { *x += 1; }
    let same = s == text;
    let out = s + text;
    let f = read;
    let mut count = f(&out);
    let mut inc = || count += 1;
    inc();
    let item = v[0];
    println!("{same} {item} {count}");
}
