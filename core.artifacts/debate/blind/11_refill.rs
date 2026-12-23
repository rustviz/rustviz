fn main() {
    let mut s = String::from("a");
    let mut i = 0;
    while i < 3 {
        let t = s;
        println!("{t}");
        s = t + "b";
        i += 1;
    }
    println!("{s}");
}
