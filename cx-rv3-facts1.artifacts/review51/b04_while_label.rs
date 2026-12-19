fn main() {
    let mut i = 0;
    'outer: while i < 3 {
        let a = String::from("a");
        for j in 0..3 {
            if i + j == 3 { break 'outer; }
        }
        i += a.len();
    }
    println!("{}", i);
}
