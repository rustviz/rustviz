fn put_away(book: String, shelf: Option<Vec<String>>) -> Vec<String> {
    let mut boxes = Vec::new();
    if let Some(mut books) = shelf {
        books.push(book);
        println!("{} books on the shelf", books.len());
    } else {
        boxes.push(book);
    }
    boxes
}
