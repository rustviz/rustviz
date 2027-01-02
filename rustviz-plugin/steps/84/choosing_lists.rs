#![allow(unused)]

fn shelves(ready: bool, mut red: String, mut blue: String, mut green: String) {
    let books = if ready || red.is_empty() {
        vec![&red, &blue]
    } else {
        vec![&green]
    };
    println!("{books:?}");
    red.push('!');
    blue.push('!');
    green.push('!');
}

fn which_book(ready: bool, mut red: String, mut blue: String) {
    let page = if ready && !red.is_empty() {
        Some(&red)
    } else {
        Some(&blue)
    };
    println!("{page:?}");
    red.push('!');
    blue.push('!');
}

fn which_list(ready: bool, mut red: String, mut blue: String) {
    let first = vec![&red];
    let second = vec![&blue];
    let books = if ready {first} else {second};
    let title = books[0];
    println!("{title}");
    red.push('!');
    blue.push('!');
}

fn visit_a_shelf(ready: bool, mut red: String, mut blue: String) {
    let mut first = vec![&red];
    let mut second = vec![&blue];
    let selected = if ready && !first.is_empty() {
        first.pop()
    } else {
        second.pop()
    };
    println!("{selected:?}");
    red.push('!');
    blue.push('!');
}

fn earlier_list(mut red: String, mut blue: String, found: bool) {
    let mut books = vec![&red];
    let saved = books.pop();
    if found && books.is_empty() {
        books.insert(0, &blue);
    }
    println!("{saved:?}");
    red.push('!');
    blue.push('!');
}

fn boxes(mut red: String, mut blue: String, found: bool) {
    let package = if found {Box::new(&red)} else {Box::new(&blue)};
    println!("{package:?}");
    red.push('!');
    blue.push('!');
}

fn choose_two(ready: bool, mut red: String, mut blue: String, mut green: String) {
    let pair = if ready { (&red, &blue) } else { (&blue, &green) };
    println!("{pair:?}");
    red.push('!');
    blue.push('!');
    green.push('!');
}
