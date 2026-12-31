#![allow(unused)]

fn bill() {
    let price = {
        2
    };
    let paid = price;
}

fn two_prices() {
    let price = 2;
    let price = {
        price + 1
    }; let paid = price;
}

fn receipt(mut amount: i32) -> i32 {
    amount = 3; amount = 4;
    amount
}

fn a_note(book: String, label: i32) {
    let title = book; let label = 4; /* The note
    continues here. */ let shelf = label;
}

fn later() {
    let total:
        i32;
    total = 3;
}

fn no_break() {
    let amount = {
        3
    }; /* The amount is in scope
    through this comment. */ let next = amount;
}
