#![allow(unused)]

fn borrowed(r: &mut i32) {
    let child = (
        &mut *r
    );
}

fn assigned(r: &mut i32) {
    let child: &mut i32;
    child = (
        &mut *r
    );
}

fn shared(r: &mut i32) {
    let child = (
        &*r
    );
}

fn print_price(mut price: i32, day: i32) {
    let old = &mut price;
    println!(
        "{} {}",
        price,
        day
    );
}

fn add_tax(mut price: i32) {
    let old = &mut price;
    price += amount(
        1
    );
}

fn amount(tax: i32) -> i32 { tax }
