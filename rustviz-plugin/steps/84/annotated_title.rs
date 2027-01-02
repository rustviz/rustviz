#![allow(unused)]

fn inferred(mut red: String, mut blue: String) {
    let mut books = vec![&red, &blue];
    let title = books[0];
    books.clear();
    let list = books;
    println!("{title}");
    red.push('!');
    blue.push('!');
}

fn annotated(mut red: String, mut blue: String) {
    let mut books = vec![&red, &blue];
    let title: &String = books[0];
    books.clear();
    let list = books;
    println!("{title}");
    red.push('!');
    blue.push('!');
}

fn literal() {
    let mut books = vec!["Emma", "Heidi"];
    let title: &str = books[0];
    books.clear();
    let list = books;
    println!("{title}");
}

fn typed_slice(mut red: String, mut blue: String) {
    let mut books = vec![red.as_str(), blue.as_str()];
    let title: &str = books[0];
    books.clear();
    let list = books;
    println!("{title}");
    red.push('!');
    blue.push('!');
}

fn compare(ready: bool, mut red: String, mut blue: String) -> bool {
    let books = vec![&red, &blue];
    let first: &String = books[0];
    let second: &String = books[1];
    ready && first != second
}
