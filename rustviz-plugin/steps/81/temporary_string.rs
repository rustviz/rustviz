#![allow(unused)]
fn make() -> String { String::from("Book") }

fn one_side(c: bool) {
    let long = c && make().len() > 2;
}

fn two_strings(c: bool) -> bool {
    c && make().len() == make().len()
}

fn in_a_test(c: bool) {
    if c || make().is_empty() {
        let title = make();
    }
}

fn the_left_side(c: bool) {
    let long = make().len() > 2 && c;
}
