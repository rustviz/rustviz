fn main() {
    let mut names = vec![String::from("Al"), String::from("Beatrix"), String::from("Cy")];
    let mut i = 0;
    let first_long = loop {
        if i == names.len() {
            break None;
        }
        if names[i].len() > 3 {
            break Some(&names[i]);
        }
        i += 1;
    };
    if let Some(name) = first_long {
        println!("long name: {name}");
    }
    names.push(String::from("Dee"));
    println!("{names:?}");
}
