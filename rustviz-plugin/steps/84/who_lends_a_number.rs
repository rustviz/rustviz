#![allow(unused)]

fn which_number(ready: bool) {
    let first = 1;
    let mut second = 2;
    let number = &mut second;
    let bag: Option<(&i32, &mut i32)> = if ready { Some((&first, number)) } else { None };
    println!("{bag:?}");
}

fn two_numbers(ready: bool) {
    let first = 1;
    let mut second = 2;
    let mut third = 3;
    let left = &mut second;
    let right = &mut third;
    let bag: Option<(&i32, &mut i32)> = if ready {
        Some((&first, left))
    } else {
        Some((&*left, &mut *right))
    };
    println!("{bag:?}");
}

fn two_books(title: &mut String, ready: bool) {
    let book = &mut *title;
    let mut red = None;
    let mut blue = None;
    if ready {
        red = Some(&*book);
    } else {
        blue = Some(&*book);
    }
    println!("{red:?} {blue:?}");
}

fn use_after(ready: bool) {
    let first = 1;
    let mut second = 2;
    let number = &mut second;
    let bag: Option<(&i32, &mut i32)> = if ready { Some((&first, number)) } else { None };
    println!("{bag:?}");
    *number = 3;
}
