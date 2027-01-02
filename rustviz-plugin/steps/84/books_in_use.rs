#![allow(unused)]

fn later_book(mut red: String, mut blue: String) {
    let mut books = vec![&red];
    let title = books[0];
    books.push(&blue);
    println!("{title}");
    red.push('!');
    blue.push('!');
}

fn change_list(mut red: String, mut blue: String) {
    let mut books = vec![&red];
    let title = books[0];
    books = vec![&blue];
    println!("{title}");
    red.push('!');
    blue.push('!');
}

fn change_title(mut red: String, mut blue: String, ready: bool) {
    let books = vec![&red];
    let mut title = books[0];
    if ready {
        title = &blue;
    }
    println!("{title}");
}

fn read(title: &String) -> bool {
    !title.is_empty()
}

fn save(ready: bool, red: String) {
    let books = vec![&red];
    let title = books[0];
    let saved = title;
    if ready && read(saved) {
        println!("{title}");
    }
}

fn questions(ready: bool, red: String, blue: String) -> bool {
    let books = vec![&red, &blue];
    let title = books[1];
    ready && !title.is_empty() || read(title)
}

fn two_lists(mut red: String, mut blue: String) {
    let books = vec![&red];
    let title = books[0];
    let more = vec![title, &blue];
    let first = more[0];
    let list = more;
    println!("{first}");
}

fn equal_ends(red: String, blue: String) -> bool {
    let books = vec![&red, &blue];
    let first = books[0];
    let last = books[1];
    first == last
}

fn initial(books: &Vec<&str>) {
    let title = books[0];
    println!("{title}");
}

fn heading(red: String, blue: String) {
    let books = vec![&red, &blue];
    let title = books[0];
    let saved = read(title);
    let other = blue;
}

fn through_name(mut red: String, mut blue: String) {
    let books = vec![&red, &blue];
    let shelf = &books;
    let first = shelf[0];
    let list = books;
    println!("{first}");
}
