fn main() {
    let books = vec!["Heidi", "Emma", "Robinson Crusoe"];
    let index = 1;

    if books.is_empty() || index >= books.len() {
        println!("No book here.");
    } else if index == 0 && books.len() > 1 {
        println!("Start with the first book.");
    } else {
        let title = books[index];
        println!("Next up: {title}");
    }
}
