enum Trace { Token(&'static str), Quiet }
impl Drop for Trace { fn drop(&mut self) {} }
fn f() {
    let t = [Trace::Token("first"), Trace::Token("second")];
    let x = Some(Trace::Token("inside"));
    drop(t);
    drop(x);
}
