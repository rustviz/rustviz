#![allow(unused)]

fn add_one(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&red];
    let changed = ready && {
        books.push(&blue);
        true
    };
    println!("{books:?} {changed}");
    red.push('!');
    blue.push('!');
}

fn clear_one(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&red, &blue];
    let changed = ready || {
        books.clear();
        false
    };
    println!("{books:?} {changed}");
    red.push('!');
    blue.push('!');
}

fn add_two(ready: bool, mut red: String, mut blue: String, mut green: String) {
    let mut books = vec![&red];
    if ready && blue.is_empty() {
        books.push(&blue);
        books.push(&green);
    }
    let count = books.len();
    println!("{count}");
    red.push('!');
    blue.push('!');
    green.push('!');
}

fn add_either(red_first: bool, mut red: String, mut blue: String) {
    let mut books = Vec::new();
    if red_first || blue.is_empty() {
        books.push(&red);
    } else {
        books.push(&blue);
    }
    println!("{books:?}");
    red.push('!');
    blue.push('!');
}

fn new_list(ready: bool, mut red: String, mut blue: String, mut green: String) {
    let mut books = vec![&red];
    if ready && !blue.is_empty() {
        books = vec![&blue, &green];
    }
    println!("{books:?}");
    red.push('!');
    blue.push('!');
    green.push('!');
}

fn add_and_copy(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&red];
    if ready && !blue.is_empty() {
        books.push(&blue);
    }
    let title = books[0];
    let moved = books;
    println!("{title}");
    red.push('!');
    blue.push('!');
}

fn copy_and_add(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&red];
    let title = books[0];
    if ready && !blue.is_empty() {
        books.push(&blue);
    }
    println!("{title}");
    red.push('!');
    blue.push('!');
}

fn add_and_read(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&red];
    if ready || !blue.is_empty() {
        books.push(&blue);
    }
    let title = books[0];
    if title.is_empty() {
        println!("{title}");
    }
    red.push('!');
    blue.push('!');
}

fn check_the_end(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&red];
    if ready && !blue.is_empty() {
        books.push(&blue);
    }
    if let None = books.pop() {
        red.push('!');
    } else {
        blue.push('!');
    }
}

fn no_later_reader(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&red];
    let changed = ready && {
        books.push(&blue);
        blue.push('!');
        true
    };
    red.push('!');
    println!("{changed}");
}
