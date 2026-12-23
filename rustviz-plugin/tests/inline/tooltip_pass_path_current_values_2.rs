fn main() {
    let mut i = 0;
    let owner = String::from("o");
    while i < 10 {
        let t = String::from("t");
        if i == 2 { break; }
        i += 1;
        if i == 4 { drop(owner); break; }
        i += 1;
        println!("{}", t);
    }
}
