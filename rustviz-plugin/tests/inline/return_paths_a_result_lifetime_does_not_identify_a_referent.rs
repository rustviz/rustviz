fn tie<'a>(x: &'a mut String, y: &'a mut String) -> &'a mut String {
    x
}
fn f(mut a: String, mut b: String) {
    let q = tie(&mut a, &mut b);
    q.clear();
}
