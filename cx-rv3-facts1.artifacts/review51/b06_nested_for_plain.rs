fn main() {
    let mut total = 0;
    for i in 0..3 {
        let a = String::from("a");
        for j in 0..i {
            total += j + a.len();
        }
    }
    println!("{}", total);
}
