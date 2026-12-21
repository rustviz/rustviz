fn main() {
    let pick = |flag: bool| -> String {
        let a = String::from("a");
        let b = String::from("b");
        if flag { a } else { b }
    };
    let s = pick(true);
    println!("{s}");
}
