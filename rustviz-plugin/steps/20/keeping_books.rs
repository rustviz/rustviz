#![allow(unused)]

fn add(a: String, b: String) {
    let mut books = vec![&a];
    books.push(&b);
    let size = books.len();
}

fn take_one(a: String, b: String) {
    let mut books = vec![&a];
    let last = books.pop();
    books.push(&b);
    println!("{last:?}");
}

fn empty_shelf(a: String) {
    let books = vec![&a; 0];
    let size = books.len();
}

fn later_element(a: String, b: String) {
    let books = vec![
        &a,
        {
            let size = b.len();
            &b
        },
    ];
}

fn read(books: Vec<&String>, position: usize) {}

fn later_argument(a: String) {
    read(vec![&a], {
        let position = 0;
        position
    });
}

fn reserve(mut numbers: Vec<usize>) {
    let old = vec![&numbers];
    numbers.push(old.len());
    let n = numbers.len();
}

fn reserve_twice(mut numbers: Vec<usize>) {
    let first = vec![&numbers, &numbers];
    let old = &numbers;
    numbers.push(first.len() + old.len());
    let n = numbers.len();
}

fn outlive_the_pointer(mut a: String) {
    let books;
    {
        let pointer = &mut a;
        books = vec![&*pointer];
    }
    let size = books.len();
    let moved = a;
}

fn refill_the_shelf(mut a: String, b: String) {
    let mut books = vec![&a];
    a.clear();
    books = vec![&b];
    let n = books.len();
    let moved = b;
}

fn replace_after_move(a: String, b: String) {
    let mut books = vec![&a];
    let first = a;
    books = vec![&b];
    let n = books.len();
    let second = b;
}

fn borrow_the_count(mut count: usize, mut n: usize) {
    let mut books = vec![&mut count];
    let first = count + 1;
    books = vec![&mut n];
    let size = books.len();
    n += 1;
}

fn after_the_block(b: String) {
    let mut books;
    {
        let a = String::new();
        books = vec![&a];
    }
    books = vec![&b];
    let size = books.len();
}

fn keeping_books(a: String, b: String) {
    let mut books = vec![&a];
    let book = &mut books;
    book.push(&b);
    let n = books.len();
    let first = a;
    let second = b;
}

fn saved_book(mut a: String, b: String) {
    let books = vec![{
        let pointer = &mut a;
        &*pointer
    }, &b];
    let n = books.len();
    let first = a;
    let second = b;
}

fn mutable_pointers(mut a: String, mut b: String) {
    let first = &mut a;
    let second = &mut b;
    let books = vec![first, second];
    let n = books.len();
    let x = a;
    let y = b;
}

fn copies(a: String) {
    let pointer = &a;
    let books = vec![pointer, pointer];
    let n = books.len();
    let first = a;
}

fn keep_tuple(a: String, b: String) {
    let right = (&a, &b);
    let left = (&a, &b);
    let books = vec![left, right];
    let n = books.len();
    let first = a;
    let second = b;
}

fn labels(name: &str) {
    let labels = vec!["The Sea", name, "By the Fire"];
    println!("{labels:?}");
}
