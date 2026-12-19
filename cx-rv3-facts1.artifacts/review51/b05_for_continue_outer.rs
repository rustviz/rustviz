fn main() {
    let mut total = 0;
    'outer: for i in 0..3 {
        let a = String::from("a");
        for j in 0..3 {
            if i * j == 2 { continue 'outer; }
            total += a.len();
        }
    }
    println!("{}", total);
}
