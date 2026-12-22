struct Desk {
    book: Option<String>,
}

impl Desk {
    fn put(&mut self, book: String) {
        if let Some(old) = self.book.replace(book) {
            println!("back to the shelf: {old}");
        } else {
            println!("the desk was empty");
        }
    }
}

fn main() {
    let mut desk = Desk { book: None };
    desk.put(String::from("Emma"));
    desk.put(String::from("Dune"));
    println!("{:?}", desk.book);
}
