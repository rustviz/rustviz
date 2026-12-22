fn show(x: &&mut String, _: ()) { println!("{x}"); }
fn pending(c: bool, s: &mut String) {
    show(&s, {
        let r = &*s;
        let n = 3;
        if n > 5 { println!("{s}"); return; }
        println!("{r}");
        if !c { return; }
    });
}
trait Act { fn act(&self); }
struct Reader<'a, 'b>(&'a &'b mut String);
impl Act for Reader<'_, '_> { fn act(&self) { println!("{}", self.0); } }
fn dynamic(c: bool, s: &mut String) {
    let act: &dyn Act = &Reader(&s);
    let r = &*s;
    let n = 3;
    if n > 5 { println!("{s}"); return; }
    println!("{r}");
    if c { act.act(); }
}
fn captured(c: bool, s: &mut String) {
    let rs = &s;
    let cl = || println!("{rs}");
    let r = &*s;
    let n = 3;
    if n > 5 { println!("{s}"); return; }
    println!("{r}");
    if c { cl(); }
}
fn future(c: bool, s: &mut String) {
    use std::future::Future;
    let rs = &s;
    let f = async { println!("{rs}"); };
    let r = &*s;
    let n = 3;
    if n > 5 { println!("{s}"); return; }
    println!("{r}");
    if c {
        let mut f = std::pin::pin!(f);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        let _ = f.as_mut().poll(&mut cx);
    }
}
