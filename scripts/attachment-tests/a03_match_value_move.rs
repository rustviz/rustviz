fn pick(k: u8) -> String {
    let s = String::from("a");
    let r = match k {
        0 => s,
        _ => {
            let t = String::from("b");
            t
        }
    };
    r
}
fn main() { pick(0); }
