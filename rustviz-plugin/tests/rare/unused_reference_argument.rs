// There is no last use of the second reference, only its declaration.
// In both bodies, "_y holds an immutable reference." Its line and
// bracket survive even if an unrelated statement is inserted.
fn first<'a, 'b>(x: &'a str, _y: &'b str) -> &'a str {
    x
}

fn after_another_statement<'a, 'b>(x: &'a str, _y: &'b str) -> &'a str {
    let unused = 0;
    x
}

fn main() {}
