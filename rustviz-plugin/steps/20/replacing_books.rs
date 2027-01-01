#![allow(unused)]

fn best_book(a: String, b: String) {
    let mut best = Some(&a);
    best = Some(&b);
    println!("{best:?}");
    let shelf = vec![a, b];
}

fn last_book(a: String, b: String) {
    let mut names = vec![&a, &b];
    let mut last = names.pop();
    last = names.pop();
    println!("{last:?}");
    let shelf = vec![a, b];
}

fn book_and_page(a: String, b: String) {
    let mut page = (&a, 2);
    page = (&b, 3);
    println!("{page:?}");
    let shelf = vec![a, b];
}

fn return_the_book(mut a: String) {
    let mut best = Some(&a);
    best = None;
    a.push('!');
}

fn choose_again(a: String, b: String) {
    let mut best = Some(&a);
    let first = best;
    best = Some(&b);
    println!("{first:?} {best:?}");
    let shelf = vec![a, b];
}

fn borrowed_twice(mut a: String, mut b: String) {
    let mut copy = Some(&mut a);
    copy = Some(&mut b);
    println!("{copy:?}");
    a.push('a');
    b.push('b');
}

fn different_shelf(a: String, b: String) {
    let mut shelf = vec![&a];
    let old = shelf;
    shelf = vec![&b];
    let book = a;
    let count = shelf.len();
}

fn put_back(a: String, b: String) {
    let mut shelf = vec![&a];
    shelf = vec![&b];
    println!("{shelf:?}");
    let books = vec![a, b];
}

fn last_title(a: String, b: String, c: String) {
    let mut title = Some(&a);
    title = Some(&b);
    title = Some(&c);
    println!("{title:?}");
    let shelf = vec![a, b, c];
}
