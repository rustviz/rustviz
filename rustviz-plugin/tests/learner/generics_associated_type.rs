trait Container {
    type Item;
    fn get(&self, i: usize) -> Option<&Self::Item>;
    fn put(&mut self, item: Self::Item);
}
struct Shelf {
    books: Vec<String>,
}
impl Container for Shelf {
    type Item = String;
    fn get(&self, i: usize) -> Option<&String> {
        self.books.get(i)
    }
    fn put(&mut self, item: String) {
        self.books.push(item);
    }
}
fn fill<C: Container>(c: &mut C, item: C::Item) {
    c.put(item);
}
fn main() {
    let mut shelf = Shelf { books: Vec::new() };
    let title = String::from("Dune");
    fill(&mut shelf, title);
    println!("{:?}", shelf.get(0));
}
