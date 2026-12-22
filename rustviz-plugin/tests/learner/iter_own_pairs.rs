struct Pairs<'a> {
    items: &'a [String],
    at: usize,
}
impl<'a> Iterator for Pairs<'a> {
    type Item = (&'a String, &'a String);
    fn next(&mut self) -> Option<Self::Item> {
        let first = self.items.get(self.at)?;
        let second = self.items.get(self.at + 1)?;
        self.at += 2;
        Some((first, second))
    }
}
fn main() {
    let mut words = vec![String::from("a"), String::from("b"), String::from("c")];
    let mut pairs = Pairs { items: &words, at: 0 };
    let joined = match pairs.next() {
        Some((x, y)) => format!("{x}{y}"),
        None => String::new(),
    };
    let more = pairs.next().is_some();
    words.push(joined);
    println!("{more} {words:?}");
}
