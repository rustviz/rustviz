struct Book {
    title: String,
    reader: Option<String>,
}
struct Library {
    books: Vec<Book>,
}
impl Library {
    fn lend(&mut self, title: &str, reader: String) -> Result<&Book, String> {
        for book in self.books.iter_mut() {
            if book.title == title && book.reader.is_none() {
                book.reader = Some(reader);
                return Ok(book);
            }
        }
        Err(reader)
    }
}
fn main() {
    let dune = Book { title: String::from("Dune"), reader: None };
    let mut library = Library { books: vec![dune] };
    let ana = String::from("Ana");
    match library.lend("Dune", ana) {
        Ok(book) => println!("{} has {:?}", book.title, book.reader),
        Err(reader) => println!("sorry {reader}"),
    }
}
