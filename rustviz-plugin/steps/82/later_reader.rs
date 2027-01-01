#![allow(unused)]

fn record(n: &mut i32, ready: bool) {}

fn read(score: &i32) -> bool {
    *score > 80
}

fn saved_points(ready: bool, mut first: i32, mut second: i32) {
    let mut page = &mut first;
    let saved;
    record(page, ready && {
        page = &mut second;
        saved = &*page;
        read(saved)
    });
}

fn saved_on_both(ready: bool, mut first: i32, mut second: i32, other: i32) {
    let mut page = &mut first;
    let mut saved = &other;
    record(page, ready && {
        page = &mut second;
        saved = &*page;
        read(saved)
    });
    // read(saved);
}

fn one_call(mut first: i32, mut second: i32) {
    let mut page = &mut first;
    let saved;
    record(page, {
        page = &mut second;
        saved = &*page;
        read(saved)
    });
    // read(saved);
}

fn keep_the_first_address(mut first: i32, mut second: i32) {
    let mut page = &mut first;
    let saved = &*page;
    record(page, {
        page = &mut second;
        read(saved)
    });
    read(saved);
}
