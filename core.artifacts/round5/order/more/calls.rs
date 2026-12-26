fn earlier(mut s: String) {
    println!("{} {}", s, s.len());
    s.clear();
}
fn later(mut s: String) {
    println!("{} {}", s.len(), s);
    s.clear();
}
fn before_exit() {
    drop({ let v = String::new(); v });
}
fn skip(slot: Option<&mut String>, t: String) -> Option<()> {
    *slot? = t;
    Some(())
}
fn elements(a: String, b: String) {
    let [ref k, _] = [a, b];
    let n = k.len();
}
fn pair(_: String, _: String) {}
fn blocks(mut value: String) {
    pair(value, { value = "again".to_owned(); value });
}
fn lengths(_: usize, _: usize) {}
fn twice(x: usize) {
    lengths(x, x);
}
fn simultaneous(p:(String,String)) {
    pair(p.0, p.1)
}
fn mutation(mut items: Vec<String>) {
    items[0] = { let s = String::new(); s };
}
fn remaining(slice: [String;3]) {
    let [_, a, _] = slice;
    drop(a);
}
