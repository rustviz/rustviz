// clos1: what a closure's code does to a variable it captures is drawn on
// that variable's column, on the row the code is written on, said as
// conditional on the closure running.
// - `edit` captures s by mutable reference; r reborrows s through it (L11)
//   until r's last use (L12).
// - `consume` captures v by value (`move`): its code moves the captured
//   value into drop (L20), after v's own line ended at the capture (L18).
fn main() {
    let mut s = String::from("hi");
    let mut edit = || {
        let r = &mut s;
        r.push('!');
    };
    edit();
    println!("{}", s);

    let v = vec![1, 2];
    let consume = move || {
        let n = v.len();
        drop(v);
        n
    };
    let n = consume();
    println!("{}", n);
}
