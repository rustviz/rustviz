struct Book {
    title: String,
    year: u32,
}

fn oldest(books: &[Book]) -> Option<&Book> {
    let mut result: Option<&Book> = None;
    for book in books {
        match result {
            Some(current) if current.year <= book.year => {}
            _ => result = Some(book),
        }
    }
    result
}

fn main() {
    let mut shelf = Vec::new();
    shelf.push(Book { title: String::from("Emma"), year: 1815 });
    shelf.push(Book { title: String::from("Dracula"), year: 1897 });

    if let Some(book) = oldest(&shelf) {
        println!("Oldest: {} ({})", book.title, book.year);
    } else {
        println!("The shelf is empty");
    }

    shelf.push(Book { title: String::from("Candide"), year: 1759 });
    println!("{} books on the shelf", shelf.len());
}
