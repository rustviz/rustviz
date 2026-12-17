// An empty enum can still impose a dropck lifetime. Under --cfg again
// the last statement must be rejected even after both payload moves.
#![allow(dead_code)]
struct D<'a>(&'a mut String);
impl Drop for D<'_> {
    fn drop(&mut self) { self.0.push('d'); }
}
enum E<'a> { A(D<'a>), B(D<'a>) }

fn consumed(flag: bool, s: &mut String) {
    let e = if flag { E::A(D(s)) } else { E::B(D(s)) };
    match e {
        E::A(x) => drop(x),
        E::B(y) => drop(y),
    }
    #[cfg(again)]
    s.push('c');
}
