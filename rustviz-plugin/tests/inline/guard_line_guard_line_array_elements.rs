fn main() {
    let names = [String::from("ann"), String::from("bob")];
    let limit = 3;
    let first = match names {
        [a, b] if limit > 2 => a + &b,
        [_, b] => b,
    };
    println!("{first}");
}
