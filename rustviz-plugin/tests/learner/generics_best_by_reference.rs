struct Scores<T> {
    items: Vec<T>,
}
impl<T: PartialOrd> Scores<T> {
    fn best(&self) -> Option<&T> {
        let mut best = self.items.first()?;
        for item in &self.items {
            if item > best {
                best = item;
            }
        }
        Some(best)
    }
}
fn main() {
    let mut words = Scores { items: vec![String::from("pear"), String::from("plum")] };
    if let Some(w) = words.best() {
        println!("best is {w}");
    }
    words.items.push(String::from("zucchini"));
    let last = words.best();
    println!("{last:?}");
}
