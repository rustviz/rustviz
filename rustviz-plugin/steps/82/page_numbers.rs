#![allow(unused)]

fn read(page: &i32) -> bool {
    *page > 0
}

fn print_page(page: &i32, ready: bool) {}

fn title() -> String {
    String::new()
}

fn choose_page(skip: bool, mut first: i32, mut second: i32) {
    let mut page = &first;
    let changed = !skip && {
        page = &second;
        true
    };
    read(page);
    first += 1;
}

fn earlier_input(skip: bool, mut first: i32, mut second: i32) {
    let mut page = &first;
    print_page(page, skip || {
        page = &second;
        !title().is_empty()
    });
    first += 1;
}

fn change_score(away: bool, mut home: i32, mut guest: i32) {
    let mut score = &mut home;
    let saved = &mut *score;
    let changed = away && {
        score = &mut guest;
        true
    };
    *saved += 1;
    *score += 2;
}

fn two_uses(copy: bool, change: bool, mut a: i32, b: i32, z: i32) {
    let mut page = &a;
    let saved;
    if copy {
        saved = page;
    } else {
        saved = &z;
        let changed = change && {
            page = &b;
            read(saved);
            a += 1;
            true
        };
    }
    // read(page);
}

fn both_ends(show: bool, first: i32) {
    let page = &first;
    let ready = &show;
    if *ready && read(page) {
        print_page(&first, true);
    }
}
