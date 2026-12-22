// Fixed error[E0384]: cannot assign twice to immutable variable `name`
fn main() {
    let teams = vec![(String::from("reds"), 3), (String::from("blues"), 5)];
    let mut table = Vec::new();
    for (mut name, mut points) in teams {
        if points > 4 {
            name = name.to_uppercase();
            points += 1;
        }
        table.push(format!("{name} {points}"));
    }
    println!("{table:?}");
}
