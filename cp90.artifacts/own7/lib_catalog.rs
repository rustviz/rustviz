use std::collections::BTreeMap;

#[derive(Debug, Clone)]
struct Book {
    title: String,
    copies: u32,
}

struct Library {
    books: BTreeMap<u32, Book>,
    next_id: u32,
}

impl Library {
    fn new() -> Self {
        Library { books: BTreeMap::new(), next_id: 1 }
    }

    fn add(&mut self, title: &str, copies: u32) -> u32 {
        let id = self.next_id;
        self.books.insert(id, Book { title: title.to_string(), copies });
        self.next_id += 1;
        id
    }

    fn lend(&mut self, id: u32) -> Result<&Book, String> {
        let book = self.books.get_mut(&id).ok_or(format!("no book {}", id))?;
        if book.copies == 0 {
            return Err(format!("{} is out", book.title));
        }
        book.copies -= 1;
        Ok(book)
    }
}

fn main() {
    let mut library = Library::new();
    let dune = library.add("Dune", 1);
    match library.lend(dune) {
        Ok(book) => println!("lent {:?}", book),
        Err(why) => println!("{}", why),
    }
    if let Err(why) = library.lend(dune) {
        println!("{}", why);
    }
}
