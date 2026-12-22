struct Book {
    title: String,
    author: String,
    pages: u32,
}

fn main() {
    let book = Book {
        title: String::from("Dune"),
        author: String::from("Herbert"),
        pages: 612,
    };
    let announce = move || println!("now reading {}", book.title);
    announce();
    println!("{} pages", book.pages);
    let author = book.author;
    announce();
    println!("by {author}");
}
