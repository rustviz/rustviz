fn post(paper: String) {}

// These two functions are supplied with the exercise.
fn next() -> i32 { 3 } // rustviz: hide
fn wait() { // rustviz: hide
    let number = next();
}

// A blank line separates this note from the helper.

fn ticket() -> String { String::from("A") } // rustviz: hide

fn borrow_a_ticket() {
    wait();
    let paper = ticket();
    let number = &paper;
    let copy = number;
    post(paper);
}
