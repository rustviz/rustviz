#![allow(unused)]

fn choose_list(use_red: bool, red: String, blue: String) {
    let books = if use_red { vec![&red] } else { vec![&blue] };
    println!("{books:?}");
    let sold = vec![red, blue];
}

fn add_book(add: bool, red: String, blue: String) {
    let mut books = vec![&red];
    if add {
        books.push(&blue);
    }
    println!("{books:?}");
    let sold = vec![red, blue];
}

fn earlier_book(add: bool, red: String, blue: String) {
    let mut books = vec![&red];
    let first = books.pop();
    if add {
        books.push(&blue);
    }
    println!("{first:?}");
    let sold = vec![red, blue];
}
