// Fixed error[E0382]: borrow of moved value: `champion`
use std::mem;

fn main() {
    let mut champion = String::from("Ada");
    let mut record = 5;
    let mut former = Vec::new();
    for (name, points) in [("Bo", 3), ("Cleo", 9), ("Dan", 12)] {
        if points <= record {
            println!("{champion} stays");
            continue;
        }
        record = points;
        former.push(mem::replace(&mut champion, name.to_string()));
    }
    println!("{champion} with {record}, before: {former:?}");
}
