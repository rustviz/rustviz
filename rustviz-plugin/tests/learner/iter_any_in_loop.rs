fn main() {
    let banned = vec![String::from("rat"), String::from("fly")];
    for guest in ["cat", "rat", "dog"] {
        if banned.iter().any(|name| name == guest) {
            println!("{guest} stays out");
            break;
        }
        println!("{guest} comes in");
    }
    println!("{}", banned.len());
}
