fn long_names(names: &[String], min: usize) -> impl Iterator<Item = &String> {
    names.iter().filter(move |name| name.len() >= min)
}

fn main() {
    let mut names = vec![String::from("Al"), String::from("Berta"), String::from("Carla")];
    let min = 4;
    let mut found = long_names(&names, min);
    let first = found.next();
    let second = found.next();
    println!("{first:?} {second:?}");
    drop(found);
    names.clear();
    println!("{}", long_names(&names, min).count());
}
