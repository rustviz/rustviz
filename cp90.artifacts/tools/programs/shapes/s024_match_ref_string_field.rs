struct Book {
    title: String,
    shelf: Option<String>,
}

fn locate(book: &Book) {
    match &book.shelf {
        Some(shelf) => println!("{} is on {shelf}", book.title),
        None => println!("{} is lent out", book.title),
    }
}
