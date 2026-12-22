use std::collections::HashSet;

fn main() {
    let mine: HashSet<i32> = HashSet::from([1, 2, 3]);
    let mut yours: HashSet<i32> = HashSet::from([2, 3, 4]);
    let both: Vec<&i32> = mine.intersection(&yours).collect();
    println!("{}", both.len());
    yours.insert(9);
    let all: HashSet<i32> = mine.union(&yours).cloned().collect();
    println!("{}", all.len());
}
