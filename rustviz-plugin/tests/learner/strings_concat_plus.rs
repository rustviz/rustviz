fn main() {
    let first = String::from("Ada");
    let last = String::from("Byron");
    let full = first + " " + &last;
    println!("{full}");
    let initials: String = full.split(' ').filter_map(|w| w.chars().next()).collect();
    println!("{initials} {last}");
    let loud = if initials.len() > 2 {
        full
    } else {
        full.to_uppercase()
    };
    println!("{loud}");
}
