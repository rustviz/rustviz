#![allow(unused)]
fn borrow_a_book(early: bool, book: String) {
    if early {
        let next = due(early);
        let title = book;
    }
}

fn due(weekend: bool) -> i32 { // rustviz: hide
    if weekend { 2 } else { 1 }
}

fn pay(fee: i32) {
    let paid = fee;
}
