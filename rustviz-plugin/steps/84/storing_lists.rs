#![allow(unused)]
fn storing_a_list(ready: bool, mut red: String, mut blue: String) {
    let books;
    books = if ready || red.is_empty() { vec![&red] } else { vec![&blue] };
    println!("{books:?}");
    red.push('!');
    blue.push('!');
}

fn replacing_a_list(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&blue];
    books = if ready && red.is_empty() { vec![&red] } else { vec![&blue] };
    println!("{books:?}");
    red.push('!');
    blue.push('!');
}

fn choose_a_page(ready: bool, mut red: String, mut blue: String) {
    let page;
    page = if ready { Some(&red) } else { Some(&blue) };
    println!("{page:?}");
    red.push('!');
    blue.push('!');
}

fn print_titles(books: Vec<&String>) {
    println!("{books:?}");
}

fn show_a_list(ready: bool, mut red: String, mut blue: String) {
    print_titles(if ready { vec![&red] } else { vec![&blue] });
    red.push('!');
    blue.push('!');
}

fn change_the_list(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&red];
    let done = ready && {
        let shelf = &mut books;
        shelf.push(&blue);
        true
    };
    println!("{books:?}");
    red.push('!');
    blue.push('!');
}

fn cleared(ready: bool, mut red: String, mut blue: String) {
    let mut first = vec![&red];
    let mut second = vec![&blue];
    let books = if ready { &mut first } else { &mut second };
    books.clear();
    println!("{books:?}");
}

fn changing_the_binding(ready: bool, mut red: String, mut blue: String) {
    let mut shelf = vec![&mut red];
    let moved = ready && {
        shelf.push(&mut blue);
        true
    };
    println!("{shelf:?}");
}

fn return_a_list(ready: bool, red: String, blue: String) {
    let mut books = vec![&red];
    let first = books[0];
    if ready || blue.is_empty() {
        books = vec![&blue];
    }
    println!("{first} {books:?}");
}

fn either_list(ready: bool, red: String, blue: String) {
    let mut books = Vec::new();
    let borrowed = &mut books;
    if ready {
        borrowed.push(&red);
    } else {
        borrowed.push(&blue);
    }
    println!("{books:?}");
}
