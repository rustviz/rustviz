fn pair(_: String, _: String) {}
fn show(_: usize, _: usize) {}
fn repeated_moves(mut s: String) {
    pair(s, { s = String::new(); s });
}
fn repeated_copy(index: usize) {
    show(index, index);
}
fn outputs(s: String) {
    println!("{} {}", s, s.len());
    println!("{} {}", s.len(), s);
    println!("{} {}", s, s);
}
fn trailing() {
    drop({ let v = String::new(); v });
}
fn receiver(mut v: Vec<usize>) {
    v.push(v.len());
}
fn nested(mut a: String, b: String, change: bool) {
    pair(if change { a } else { b }, { a = String::new(); a });
}
fn select(a: String, b: String) {
    drop({drop(a); b});
}
fn two<'a>(_: &'a String, _: &'a String) {}
fn both(s: String) {
    two(&s,&s);
}
fn indirect(s: String, mut sink: impl FnMut(String)) {
    sink(s);
}
macro_rules! see {
    ($s:expr) => { println!("{} {}", $s, $s.len()) }
}
fn from_user(s: String) {
    see!(s);
}
