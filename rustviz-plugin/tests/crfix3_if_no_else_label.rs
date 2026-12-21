// D71.3: an `if` with no `else` has no Else path: when the condition is
// false, control just goes on after the if. Say "If the condition is
// false", not "On the Else path".
fn main() {
    let s = String::from("a");
    let n = 'blk: {
        if s.len() > 0 {
            break 'blk s.len();
        }
        let t = s;
        t.len()
    };
    println!("{}", n);
}
