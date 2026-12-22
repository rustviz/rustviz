fn main() {
    let mut teams = vec![String::from("red"), String::from("old"), String::from("blue")];
    let mut i = 0;
    while i < teams.len() {
        if teams[i] == "old" {
            let gone = teams.swap_remove(i);
            println!("removed {gone}");
        } else {
            i += 1;
        }
    }
    println!("{teams:?}");
}
