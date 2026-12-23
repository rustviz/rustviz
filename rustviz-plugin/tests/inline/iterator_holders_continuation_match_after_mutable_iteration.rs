fn main() {
    let mut v = vec![1, 2, 3, 4, 5];
    let third = &v[2];
    println!("{third}");
    v.push(6);
    let first = v[0];
    v.push(7);
    println!("{first}");
    for i in &mut v {
        *i += 50;
    }
    match v.get(2) {
        Some(x) => println!("{x}"),
        None => println!("none"),
    }
    let mut names = Vec::new();
    let s = String::from("bob");
    names.push(s);
    let first_name = &names[0];
    println!("{first_name}");
}
