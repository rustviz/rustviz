fn keep_reading() {
    let book = String::from("Maps");
    look(&book);
    give(book);
}

// This one takes ownership.
fn give(book: String) {} // rustviz: hide
fn look(book: &String) {
    let title = book;
}
