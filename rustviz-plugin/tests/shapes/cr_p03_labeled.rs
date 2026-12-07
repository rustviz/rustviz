// shape: loops: break 'outer with a value from inside a for loop.
// Found by crtri (probes/src/p03_labeled.rs); class CR15.
fn main() {
    let v = vec![String::from("a"), String::from("b")];
    let r = 'outer: loop {
        for s in v {
            if s.len() > 0 {
                break 'outer s;
            }
        }
        break String::new();
    };
    println!("{}", r);
}
