fn main() {
    let mut v = vec![String::from("a")];
    let Some(s) = v.first_mut() else {
        println!("empty");
        return;
    };
    println!("found");
    s.push('b');
    println!("{:?}", v);
}
