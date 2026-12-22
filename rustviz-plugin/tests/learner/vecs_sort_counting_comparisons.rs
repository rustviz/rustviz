fn main() {
    let mut words = vec![String::from("fig"), String::from("banana"), String::from("kiwi")];
    let mut comparisons = 0;
    words.sort_by(|a, b| {
        comparisons += 1;
        b.len().cmp(&a.len())
    });
    println!("{words:?}");
    if comparisons > 2 {
        println!("{comparisons} comparisons");
    }
}
