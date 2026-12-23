fn main() {
    let c = false;
    let s = String::from("s");
    let r = &s;
    if c || r.len() > 1 {
        println!("yes");
    }
}
