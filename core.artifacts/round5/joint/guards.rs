struct Watch<'a>(&'a mut String);
impl Drop for Watch<'_> {
    fn drop(&mut self) { self.0.clear(); }
}
fn hold(s: &mut String, t: &mut String, c: bool) {
    let v = [Watch(s), Watch(t)];
    if c {
        let [x, _] = v;
        drop(x);
    } else {
        let [_, y] = v;
        drop(y);
    }
}
enum E { A(String, Vec<u8>) }
fn different(v:E, c:bool) {
    if c {
        let E::A(x,_) = v;
        drop(x)
    } else {
        let E::A(_,y) = v;
        drop(y)
    }
}
