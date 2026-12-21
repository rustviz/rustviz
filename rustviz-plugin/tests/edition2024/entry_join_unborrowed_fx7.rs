fn main() {
    let y = Some(1);
    let a = String::from("a");
    let t = String::from("t");
    if let Some(_n) = y && { drop(t); a.len() > 3 } {
        println!("long");
    } else {
        println!("short {}", a);
    }
}
