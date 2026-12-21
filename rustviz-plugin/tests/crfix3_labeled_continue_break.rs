// CR15: `continue 'rows` and `break 'rows` leave the inner loop, so j's
// scope ends there. The exit is the outer loop going on (continue) or ending
// (break), not "the loop" (j's own loop).
fn main() {
    let mut out = Vec::new();
    'rows: for i in 0..3 {
        let row = String::from("r");
        for j in 0..3 {
            if j == i { continue 'rows; }
            if j > 1 { break 'rows; }
        }
        out.push(row);
    }
    println!("{:?}", out);
}
