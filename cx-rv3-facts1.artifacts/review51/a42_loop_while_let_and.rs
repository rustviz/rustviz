fn main() {
    let mut v = vec![String::from("a"), String::from("b")];
    let mut kept = None;
    while let Some(s) = v.pop() {
        if s.len() == 1 && kept.is_none() {
            kept = Some(s);
            continue;
        }
        println!("{}", s);
    }
    println!("{:?}", kept);
}
