#![allow(unused)]

fn read(book: String) -> bool {
    book.len() > 10
}

fn first_two(ready: bool, sent: bool, open: bool) {
    let results = vec![ready && sent, !ready || open];
    println!("{results:?}");
}

fn before_a_move(ready: bool, book: String) {
    let results = vec![ready, ready && read(book)];
    println!("{results:?}");
}

fn repeat(ready: bool, code: i32) {
    let results = vec![ready || code == 2; 3];
    println!("{results:?}");
}

fn a_pair(open: bool, ready: bool) -> (bool, bool) {
    (open && ready, !open || !ready)
}

fn finished(ready: bool, n: u32) -> bool {
    ready && vec![n].len() > 0
}

fn touch(ready: bool, title: String) -> bool {
    ready || vec![title].is_empty()
}

fn take(ready: bool, title: String) -> bool {
    ready && vec![title].pop().is_some()
}

fn check(ready: bool, book: String) {
    let ok = ready && vec![&book].len() > 0;
    let closing = book;
}

fn at_least_one(ready: bool, book: String) {
    let ok = ready && vec![&book].pop().is_some();
    let closing = book;
}

fn try_both(ready: bool, more: bool, book: String) -> bool {
    (ready || !vec![&book].is_empty()) && (more || book == "Trees")
}

fn pair_of_lists(ready: bool, other: bool) {
    let answers = vec![ready && other, ready || other];
    let marks = vec![answers, vec![ready && !other]];
    println!("{marks:?}");
}

fn first_in_line(ready: bool, title: String, mut results: Vec<bool>) {
    results.push(ready && read(title));
    println!("{results:?}");
}

fn borrowed_in_an_argument(ready: bool, mut results: Vec<bool>) {
    results.push(ready || results.is_empty());
}

fn a_printed_list(ready: bool, code: i32) {
    println!("{:?}", vec![ready && code == 1]);
}

fn a_test_in_a_call(ready: bool, n: i32) {
    println!("{:?}", Some(ready && n > 0));
}
