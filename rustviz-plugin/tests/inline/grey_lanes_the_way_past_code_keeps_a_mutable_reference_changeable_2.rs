struct Shelf {
    books: Vec<u32>,
}

fn tidy(shelf: &mut Shelf, full: bool) {
    if full {
        shelf.books.clear();
        println!("empty");
    }
    shelf.books.push(1);
}
