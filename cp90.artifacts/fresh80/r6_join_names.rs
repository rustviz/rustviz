fn join(names: &[String]) -> String {
    let mut line = String::new();
    for (index, name) in names.iter().enumerate() {
        if index > 0 {
            line.push_str(", ");
        }
        line.push_str(name);
    }
    line
}

fn main() {
    let mut guests = vec![String::from("Eva"), String::from("Noah")];
    guests.push(String::from("Mina"));

    let line = join(&guests);
    println!("Guests: {}", line);
    println!("{} chairs needed", guests.len());
}
