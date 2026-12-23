struct Token;
impl Drop for Token {
    fn drop(&mut self) {}
}
fn parts(flag: bool) {
    let b = Box::new((Token, ()));
    match *b {
        (t, _) if flag => drop(t),
        pair => drop(pair),
    }
}
