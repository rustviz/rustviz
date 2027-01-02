fn look(book: &String) {
    println!("{book}");
} // Rust refuses a second call of look
// if give comes before it.
fn give(book: String) {} // rustviz: hide

fn main() {
    let book = String::from("Maps");
    look(&book);
    look(&book);
    give(book);
}
