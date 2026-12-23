const PRIVATE: usize = 1; // rustviz: hide
fn main() {
    let mut total = 0;
    'outer: for i in 0..3 {
        let a = String::from("a");
        for j in 0..3 {
            let b = String::from("b");
            if i * j == 2 { break 'outer; }
            total += b.len() + a.len();
        }
    }
    println!("{}", total);
}
