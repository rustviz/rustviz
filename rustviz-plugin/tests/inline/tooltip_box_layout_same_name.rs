struct Token;
impl Drop for Token {
    fn drop(&mut self) {}
}
fn main() {
    let b = Box::new(Token);
    let t = *b;
    let b = Box::new(String::new());
    let s = *b;
    drop(t);
    drop(s);
}
