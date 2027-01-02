#![allow(unused)]

fn first(title: &String) -> &String { title }

fn a_phone_book(ready: bool, red: String, blue: String) {
    let titles = vec![if ready { first(&red) } else { &blue }];
    println!("{titles:?}");
}

fn two_titles(ready: bool, swap: bool, red: String, blue: String) {
    let titles = vec![
        if ready { &red } else { &blue },
        if swap { &blue } else { &red },
    ];
    println!("{titles:?}");
}

fn repeated_title(ready: bool, red: String, blue: String) {
    let titles = vec![if ready { &red } else { &blue }; 3];
    println!("{titles:?}");
}

fn book_list(ready: bool, red: String, blue: String) {
    let books = vec![if ready { red } else { blue }];
    println!("{books:?}");
}

fn read_books(ready: bool, red: String, blue: String) {
    let books = vec![&red, if ready { &red } else { &blue }];
    let title = books[1];
    println!("{title}");
}

fn print_titles(first: bool) {
    let titles = vec![if first {
        "one"
    } else {
        "two"
    }];
    println!("{titles:?}");
}

fn address_of_title(first: bool, red: String, blue: String) {
    let titles = vec![if first {
        &red
    } else {
        &blue
    }];
    let titles_again = vec![match first {true => &red, false => &blue}; 2];
    println!("{titles:?} {titles_again:?}");
}
