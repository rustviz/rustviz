struct Library {
    books: Vec<String>,
    motto: String,
}

fn pick(library: &Library, start: char) -> &str {
    for book in &library.books {
        if book.starts_with(start) {
            return book;
        }
    }
    &library.motto
}
