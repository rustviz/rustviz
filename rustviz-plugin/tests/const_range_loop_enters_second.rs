// crfix1 CR22: the second constant range loop runs exactly once (after
// an earlier loop that runs three times).
fn main() {
    let s = String::from("a");
    for i in 0..3 {
        let t = String::from("t");
        println!("{} {}", i, t);
    }
    for _ in 0..3 {
        drop(s);
        break;
    }
}
