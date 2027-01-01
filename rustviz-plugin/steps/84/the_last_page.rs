pub fn a_book_on_loan(mut book: String) {
    let page = Some(&book);
    if let None = page {
        println!("none");
    }
    book.push('!');
}

pub fn the_last_page(mut book: String) {
    let mut pages = vec![&book];
    if let None = pages.pop() {
        println!("none");
    }
    book.push('!');
}

pub fn check_both_ways(mut book: String) {
    let mut pages = vec![&mut book];
    match pages.pop() {
        None => { book.push('?'); }
        _ => { book.push('!'); }
    }
}

pub fn look_again(mut book: String) {
    let page = Some(&book);
    if let None = page {
        println!("none");
    }
    println!("{page:?}");
    book.push('!');
}

pub fn read_the_tag(mut book: String) {
    let mut pages = vec![&mut book];
    let last = pages.pop();
    match last {
        None => println!("empty"),
        _ => println!("full"),
    }
    book.push('!');
}

pub fn ready_to_read(mut book: String, ready: bool) {
    let mut pages = vec![&book];
    if let None = pages.pop() {
        println!("none");
    } else if ready && book.is_empty() {
        book.push('!');
    }
    println!("{book}");
}

pub fn count_the_pages(mut book: String, ready: bool) {
    let mut pages = vec![&book];
    let empty = ready || pages.is_empty();
    if let None = pages
        .pop()
    {
        println!("{empty}");
    }
    book.push('!');
}

pub fn read_both(mut red: String, mut blue: String) {
    let mut books = vec![&red, &blue];
    if let None = books.pop() {
        println!("none");
    }
    red.push('!');
    blue.push('!');
}
