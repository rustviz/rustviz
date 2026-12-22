struct Book {
    title: String,
    reader: Option<String>,
}

fn lend(books: &mut Vec<Book>, title: &str, reader: String) -> Result<(), String> {
    let Some(book) = books.iter_mut().find(|b| b.title == title) else {
        return Err(format!("{reader} wants a book we don't have"));
    };
    if let Some(other) = &book.reader {
        return Err(format!("{other} has it"));
    }
    book.reader = Some(reader);
    Ok(())
}

fn main() {
    let mut books = vec![Book { title: String::from("Emma"), reader: None }];
    for name in ["Ida", "Max"] {
        match lend(&mut books, "Emma", name.to_string()) {
            Ok(()) => println!("{name} can read"),
            Err(reason) => println!("{reason}"),
        }
    }
    println!("{:?}", books[0].reader);
}
