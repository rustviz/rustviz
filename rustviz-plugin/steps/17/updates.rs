#![allow(unused)]

fn add_tax(mut price: f64, tax: f64) {
    let old = &mut price;
    price += tax;
    let total = price;
}

fn see_price(mut price: f64, tax: f64) {
    let old = &price;
    price += tax;
    let total = price;
}

fn per_day(mut hours: i32, days: i32) {
    let old = &mut hours;
    hours /= days;
    let daily = hours;
}

fn double(mut count: i32) {
    let old = &mut count;
    count += count;
    let total = count;
}
