struct Book {
    title: String,
    available: bool,
}

struct Library {
    books: Vec<Book>,
}

impl Library {
    fn add(&mut self, title: &str) {
        let book = Book { title: title.to_string(), available: true };
        self.books.push(book);
    }

    fn check_out(&mut self, title: &str) -> bool {
        for book in self.books.iter_mut() {
            if book.title == title && book.available {
                book.available = false;
                return true;
            }
        }
        false
    }
}

fn main() {
    let mut library = Library { books: Vec::new() };
    library.add("Dune");
    library.add("Emma");
    let first = library.check_out("Dune");
    let second = library.check_out("Dune");
    println!("first try: {}, second try: {}", first, second);
}
