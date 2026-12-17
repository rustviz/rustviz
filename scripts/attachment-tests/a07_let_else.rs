fn f(o: Option<String>) -> usize {
    let s = String::from("a");
    let Some(t) = o else {
        drop(s);
        return 0;
    };
    s.len() + t.len()
}
fn main() { f(None); }
