struct Flip(bool);
impl Iterator for Flip {
    type Item = String;
    fn next(&mut self) -> Option<String> {
        self.0 = !self.0;
        self.0.then(String::new)
    }
}
fn check(mut flip: Flip) {
    while let Some(x) = flip.next() { drop(x); }
    if let Some(y) = flip.next() { drop(y); }
}
