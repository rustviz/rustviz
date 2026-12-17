struct In { a: Vec<i32>, b: Vec<i32> }
struct Out { inn: In }
fn main() {
    let mut o = Out { inn: In { a: vec![1], b: vec![] } };
    let a = &o.inn.a;
    let b = &mut o.inn.b;
    b.push(a[0]);
}
