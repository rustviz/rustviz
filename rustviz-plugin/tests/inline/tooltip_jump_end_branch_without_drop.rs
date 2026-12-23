fn main() {
    let mut total = 0;
    for i in 0..3 {
        let a = String::from("a");
        if i == 2 { break; }
        total += a.len();
    }
    println!("{}", total);
}
