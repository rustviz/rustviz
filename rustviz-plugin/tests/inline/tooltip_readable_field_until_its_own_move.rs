struct Q { a: String, b: String, c: u32, d: Vec<u8> }
pub fn f() -> usize {
    let q = Q { a: String::new(), b: String::new(), c: 3, d: vec![] };
    let a = q.a;
    let b = q.b;
    let n = q.d.len() + q.c as usize;
    n + a.len() + b.len()
}
