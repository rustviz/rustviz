fn main() {
    let guests = vec![String::from("Al"), String::from("Berta"), String::from("Carlos")];
    let min = 3;
    let mut line = String::from("welcome");
    guests.iter().filter(|name| name.len() > min).for_each(|name| {
        line.push(' ');
        line.push_str(name);
    });
    line.push('!');
    println!("{line}");
    println!("{} invited", guests.len());
}
