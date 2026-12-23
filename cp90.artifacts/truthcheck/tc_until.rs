struct P { a: Vec<i32>, b: Vec<i32> }
fn main() {
    let mut p = P { a: vec![1], b: vec![] };
    let a = &p.a;
    let b = &mut p.b;
    b.push(a[0]);
}
