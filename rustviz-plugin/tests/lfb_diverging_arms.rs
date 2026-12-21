// cx-rv3-lfB (D41): a `let` that gets its value from two arms of a `match`
// (so its lane divides there, D16) whose last arm diverges through a macro
// the student wrote (`panic!`, `todo!`, `unimplemented!`, `unreachable!`)
// or a `-> !` function. Each such arm panics on its row and never gives the
// binding a value; its stop bar marks that it never reaches the join.
fn fail() -> ! {
    panic!("no")
}

fn panics(n: i32) -> String {
    let s = match n {
        0 => String::from("zero"),
        1 => String::from("one"),
        _ => panic!("too big"),
    };
    s
}

fn todos(n: i32) -> String {
    let s = match n {
        0 => String::from("zero"),
        1 => String::from("one"),
        _ => todo!(),
    };
    s
}

fn unimplemented(n: i32) -> String {
    let s = match n {
        0 => String::from("zero"),
        1 => String::from("one"),
        _ => unimplemented!(),
    };
    s
}

fn unreachable(n: i32) -> String {
    let s = match n {
        0 => String::from("zero"),
        1 => String::from("one"),
        _ => unreachable!(),
    };
    s
}

fn never(n: i32) -> String {
    let s = match n {
        0 => String::from("zero"),
        1 => String::from("one"),
        _ => fail(),
    };
    s
}
