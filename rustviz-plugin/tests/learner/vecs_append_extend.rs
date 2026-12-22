fn main() {
    let mut all = vec![String::from("a")];
    let mut more = vec![String::from("b"), String::from("c")];
    let extra = [String::from("d")];
    all.append(&mut more);
    println!("{}", more.len());
    all.extend(extra);
    more.push(String::from("e"));
    let tail = all.split_off(2);
    println!("{:?} {:?} {:?}", all, tail, more);
}
