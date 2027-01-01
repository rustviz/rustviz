pub fn count_letters(books: Vec<String>) -> usize {
    (&books[0]).len()
}

pub fn count_books(shelves: Vec<Vec<i32>>, ready: bool) -> bool {
    ready && !(&shelves[0]).is_empty()
}

pub fn two_titles(books: Vec<String>, ready: bool) -> bool {
    (&books[0]).is_empty() || (ready && (&books[1]).len() > 0)
}

pub fn add_a_book(mut books: Vec<String>, next: String, ready: bool) {
    if ready && (&books[0]).is_empty() {
        books.push(next);
    } else {
        println!("{}", (&books[0]).len());
    }
    println!("{}", books.len());
}

pub fn print_the_length(books: Vec<String>) {
    println!("{}", (&books[0]).len());
}

pub fn long_title(books: Vec<String>, place: usize) -> bool {
    place < books.len()
        && (&books[place])
            .len() > 2
}
