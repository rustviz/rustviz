// Fixed error[E0505]: cannot move out of `book` because it is borrowed
struct Book {
    title: String,
    pages: u32,
}

fn main() {
    let mut shelf = Vec::new();
    let mut thickest = String::new();
    let mut most = 0;
    for (name, pages) in [("Emma", 474), ("Dune", 612), ("Momo", 304)] {
        let book = Book { title: name.to_string(), pages };
        let title = book.title.clone();
        shelf.push(book);
        if pages > most {
            most = pages;
            thickest = title;
        }
    }
    println!("{thickest}, {} books", shelf.len());
    println!("{}", shelf[0].title.len() as u32 + shelf[0].pages);
}
