// D46: a statement with no mark of its own on its row (a receipt, a drop, a
// call's result passed straight into another call) goes to a mark of its
// function on that row, else to the logo of a call on that row, else (D46.4)
// to its receiving or producing call's ƒ. Never to another function's mark.

// A body with no column: its receipt goes on String::from's logo (D46 step 2).
fn make() -> String {
    String::from("x")
}

fn show(n: usize) {
    println!("{n}");
}

fn id(n: usize) -> usize {
    n
}

// No column and no call's logo on the row: show's ƒ, drawn on the row.
fn header_only() {
    show(id(3));
}

fn main() {
    let v = vec![1, 2, 3];
    // len's result goes straight into show: on v's dot on this row (step 1).
    show(v.len());
    let s = make();
    println!("{s}");
    header_only();
}
