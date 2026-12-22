// Fixed error[E0382]: use of moved value: `guests`
fn add_guest(mut guests: Vec<String>, name: &str) -> (Vec<String>, bool) {
    if guests.iter().any(|guest| guest == name) {
        return (guests, false);
    }
    guests.push(name.to_string());
    (guests, true)
}

fn main() {
    let guests = vec![String::from("Ana")];
    let (guests, first) = add_guest(guests, "Bo");
    let (guests, second) = add_guest(guests, "Ana");
    println!("{first} {second}");
    println!("{guests:?}");
}
