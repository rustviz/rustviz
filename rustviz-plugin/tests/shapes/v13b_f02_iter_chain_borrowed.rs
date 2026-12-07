// shape: strings: iter().filter().collect::<Vec<&String>>() then into_iter().
// Found by ver13b (probes/fresh/f02_iter_chain_borrowed.rs).
fn main() {
    let words = vec![String::from("apple"), String::from("kiwi"), String::from("banana")];
    let min = 5;
    let long: Vec<&String> = words.iter().filter(|w| w.len() >= min).collect();
    let lens: Vec<usize> = long.iter().map(|w| w.len()).collect();
    let total: usize = words.iter().map(|w| w.len()).sum();
    println!("{:?} {:?} {}", long, lens, total);
    let owned: Vec<String> = words.into_iter().filter(|w| w.starts_with('b')).collect();
    println!("{:?}", owned);
}
