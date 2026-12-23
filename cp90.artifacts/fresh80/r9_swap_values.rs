fn swap_names(first: &mut String, second: &mut String) {
    let saved = first.clone();
    *first = second.clone();
    *second = saved;
}

fn main() {
    let mut host = String::from("Paula");
    let mut guest = String::from("Viktor");
    println!("{} hosts {}", host, guest);

    swap_names(&mut host, &mut guest);
    println!("{} hosts {}", host, guest);

    let host_name = &host;
    println!("The table is under {}", host_name);
}
