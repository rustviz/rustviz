fn main() {
    let s = String::from("a");
    let n = {
        let t = s;
        t.len()
    };
    println!("{}", n);
}
