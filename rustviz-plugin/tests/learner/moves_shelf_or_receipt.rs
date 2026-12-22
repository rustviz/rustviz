fn store(shelf: &mut Vec<String>, mut book: String, limit: usize) -> Option<String> {
    if shelf.len() < limit {
        shelf.push(book);
        book = String::from("receipt");
    } else if book.is_empty() {
        return None;
    }
    Some(book)
}

fn main() {
    let mut shelf = Vec::new();
    let first = store(&mut shelf, String::from("Dune"), 1);
    let second = store(&mut shelf, String::from("Emma"), 1);
    println!("{first:?} {second:?} {shelf:?}");
}
