fn main() {
    let s = String::from("a");
    let t = 'outer: {
        if s.len() > 3 { break 'outer s; }
        String::from("short")
    };
    println!("{}", t);
}
