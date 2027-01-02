#![allow(unused)]

fn before_the_push(ready: bool, mut red: String, mut blue: String) {
    let mut books = Vec::new();
    blue.push('!');
    if ready {
        books.push(&red);
        blue.push('!');
    } else {
        books.push(&blue);
        red.push('!');
    }
    println!("{books:?}");
}

fn after_a_sale(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&red];
    let sale = ready && {
        books = vec![&blue];
        red.push('!');
        true
    };
    println!("{books:?}");
}

fn a_late_book(ready: bool, late: bool, mut red: String, mut blue: String) {
    let mut books = Vec::new();
    let added = ready && {
        books.push(&red);
        true
    };
    if late && added {
        books.push(&blue);
    }
    println!("{books:?}");
    red.push('!');
    blue.push('!');
}

fn both_ways(ready: bool, mut red: String, mut blue: String) {
    let mut books = vec![&red];
    let selected = if ready {
        books.push(&blue);
        books.pop()
    } else {
        books.clear();
        blue.push('!');
        books.pop()
    };
    println!("{selected:?}");
    red.push('!');
    blue.push('!');
}

fn visit_one_list(ready: bool, mut red: String, mut blue: String) {
    let mut first = vec![&red];
    let mut second = vec![&blue];
    let pages = if ready {
        first.pop()
    } else {
        second.pop()
    };
    println!("{pages:?}");
}
