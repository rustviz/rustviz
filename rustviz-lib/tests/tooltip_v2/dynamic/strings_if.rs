fn main() {
    let values = vec!["a"];
    let words = &values;
    let n = 1;
    if n > 0 && words.len() > 2 {
        println!("{}", n);
    }
}
