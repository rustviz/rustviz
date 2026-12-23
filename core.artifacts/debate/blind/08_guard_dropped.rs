struct Note<'a>(&'a mut String);

impl Drop for Note<'_> {
    fn drop(&mut self) {
        self.0.push('.');
    }
}

fn main() {
    let mut s = String::from("a");
    let g = Note(&mut s);
    if g.0.len() > 3 {
        drop(g);
        s.push('b');
    }
}
