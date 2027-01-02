#![allow(unused)]

fn read_books(books: Vec<&String>, ready: bool) {
    if ready {
        println!("{books:?}");
    }
}

fn when_ready(ready: bool, mut red: String, mut blue: String) {
    read_books(
        if ready { vec![&red] } else { vec![&blue] },
        {
            let now = !ready;
            now
        },
    );
    red.push('!');
    blue.push('!');
}

fn one_choice(ready: bool, mut red: String, mut blue: String) {
    let first = vec![&red];
    let second = vec![&blue];
    read_books(
        if ready { first } else { second },
        {
            let now = !ready;
            now
        },
    );
    red.push('!');
    blue.push('!');
}

fn first_and_second(ready: bool, red: String, blue: String) {
    let first = vec![&red];
    let second = vec![&blue];
    let books;
    books = if ready { first } else { second };
    println!("{books:?}");
}
