#![allow(unused)]

fn record(n: &mut i32, happy: bool) {}

fn good(score: &i32) -> bool {
    *score > 80
}

fn skip_a_read(n: &mut i32, ready: bool) {
    let score = &*n;
    record(n, ready && good(score));
}

fn read_twice(n: &mut i32, ready: bool) {
    let score = &*n;
    record(n, good(score) || (ready && good(score)));
}

fn read_in_block(n: &mut i32, ready: bool) {
    let score = &*n;
    record(n, ready && {
        good(score)
    });
}

fn add_flag(mut list: Vec<bool>, ready: bool) {
    let saved = &list;
    list.push(ready || saved.is_empty());
}

fn change_page(ready: bool, mut first: i32, mut second: i32) {
    let mut page = &mut first;
    record(page, ready && {
        page = &mut second;
        *page += 1;
        true
    });
    *page += 1;
}

fn earlier_score(ready: bool, mut first: i32, mut second: i32) {
    let mut page = &mut first;
    let score = &*page;
    record(page, ready && {
        page = &mut second;
        good(score)
    });
    // good(score);
}
