pub struct Keep<'a>(&'a String);

impl Drop for Keep<'_> {
    fn drop(&mut self) {}
}

pub fn later(a: String, b: String, d: String, c: bool) -> usize {
    let mut h = Keep(&a);
    let n = h.0.len();
    h = if c {
        Keep(&b)
    } else {
        Keep(&d)
    };
    n + h.0.len()
}

pub fn at_once(a: String, b: String) -> usize {
    let mut h = Keep(&a);
    let n = h.0.len();
    h = Keep(&b);
    n + h.0.len()
}
