fn main() {
    let values = vec!["a"];
    let words = &values;
    let opt = Some(1);
    if let Some(x) = opt && words.len() > 2 {
        println!("{}", x);
    }
}
