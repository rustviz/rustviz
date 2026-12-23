struct P<T> { a: T, b: String }
fn certain<T>(a: T, b: String, test: fn() -> Option<()>) -> Option<()> {
    let p = P { a, b };
    drop(p.a);
    test()?;
    drop(p.b);
    test()?;
    Some(())
}
fn open<T>(a: T, b: String, test: fn() -> Option<()>) -> Option<()> {
    let q = P { a, b };
    drop(q.b);
    test()?;
    drop(q.a);
    test()?;
    Some(())
}
fn main() {}
