fn main() {
    let mut v = Vec::new();
    for n in 0..10 {
        let s = String::from("x");
        let t = String::from("y");
        if n == 3 { v.push(s); } else { drop(s); }
        if n == 6 { v.push(t); }
    }
    println!("{}", v.len());
}
