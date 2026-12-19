fn main() {
    let mut total = 0;
    for i in 1..3 {
        let a = String::from("a");
        for j in 1..i {
            total += j + a.len();
        }
        for k in 0..i {
            total += k + a.len();
        }
    }
    println!("{}", total);
}
