#![allow(unused)]

fn add_a_book(a: String, b: String) {
    let mut v = vec![&a];
    v.push(&b);
    let n = v.len();
    let first = a;
    let second = b;
}

fn last_push(a: String, b: String) {
    let mut v = vec![&a];
    v.push(&b);
    let first = a;
    let second = b;
}

fn moving_the_list(a: String, b: String) {
    let r = &b;
    let books = vec![
        &a,
        {
            let count = 1;
            r
        },
    ];
    let shelf = books;
    let size = shelf.len();
    let first = a;
    let second = b;
}

fn two_shelves(a: String, b: String) {
    let left = vec![&a];
    let right = vec![&b];
    let library = vec![left, right];
    println!("{library:?}");
    let first = a;
    let second = b;
}

fn borrow_twice(a: String) {
    let books = vec![&a, &a];
    println!("{books:?}");
    let first = a;
}

fn repeat(a: String) {
    let books = vec![&a; 3];
    let n = books.len();
    let first = a;
}

fn no_copies(a: String) {
    let books = vec![&a; 0];
    let n = books.len();
    let first = a;
}

fn mutable_books(mut a: String, mut b: String) {
    let mut books = vec![&mut a, &mut b];
    books.clear();
    let first = a;
    let second = b;
}

fn read(books: Vec<&String>, position: usize) {}

fn lend(a: String, b: String) {
    read(vec![&a, &b], {
        let position = 1;
        position
    });
    let first = a;
    let second = b;
}

fn ask(books: &Vec<&String>) -> usize {
    books.len()
}

fn lend_again(a: String, b: String) {
    let books = vec![&a, &b];
    let pointer = &books;
    let n = ask(pointer);
    let first = a;
    let second = b;
}

fn take_one(a: String, b: String) {
    let mut books = vec![&a];
    let last = books.pop();
    books.push(&b);
    println!("{last:?}");
    let first = a;
    let second = b;
}

fn another_list(a: String, b: String) {
    let mut books = vec![&a];
    let old = books;
    books = vec![&b];
    let first = a;
    let n = books.len();
    let second = b;
}

fn unused(a: String, b: String) {
    vec![&a, &b];
    let first = a;
    let second = b;
}

fn temporary(a: String, b: String) {
    let books = vec![&a, &b];
    let first = a;
    let second = b;
}

fn optional_books(a: String, b: String) {
    let books = vec![Some(&a), None, Some(&b)];
    println!("{books:?}");
    let first = a;
    let second = b;
}

fn boxed_books(a: String, b: String) {
    let books = vec![Box::new(&a), Box::new(&b)];
    println!("{books:?}");
    let first = a;
    let second = b;
}
