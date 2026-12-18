fn choose(k: u8) {
    let v = String::from("x");
    match k {
        0 => drop(v),
        1 => println!("{}", v),
        _ => drop(v),
    }
}
fn main() {choose(2);}
