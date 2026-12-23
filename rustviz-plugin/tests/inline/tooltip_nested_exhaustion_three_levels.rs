fn main() {
    let mut total = 0;
    for i in 1..3 {
        let a = String::from("a");
        for j in 1..i {
            let b = String::from("b");
            for k in 0..j {
                total += k + a.len() + b.len();
            }
        }
    }
    println!("{}", total);
}
