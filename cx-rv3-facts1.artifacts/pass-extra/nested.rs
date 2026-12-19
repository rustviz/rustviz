fn main() {
    let v = vec![1, 2];
    for i in 0..3 {
        for a in &v { println!("{a}"); }
        for b in &v { println!("{b}"); }
        for x in &v {
            println!("{x}");
        }
        println!("{i}");
    }
}
