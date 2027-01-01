fn lend(title: String) {
    println!("You borrowed {title}.");
}

fn main() {
    let book = String::from("The Secret Garden");
    let copies = 2;
    let reserved = true;

    if book.is_empty() || copies == 0 {
        println!("No book available.");
    } else if reserved && copies == 1 {
        println!("{book} is reserved.");
    } else {
        lend(book);
    }
}
