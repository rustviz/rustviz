fn main() {
    let mut total = 0;
    'outer: for i in 0..3 {
        let a = String::from("a");
        loop {
            if i == 2 { break 'outer; }
            break;
        }
        total += a.len();
    }
    println!("{}", total);
}
