fn main() {
    let order = vec!["small", "medium", "large"];
    let mut shirts = vec![String::from("large"), String::from("small")];
    shirts.sort_by_key(|shirt| order.iter().position(|size| size == shirt));
    println!("{shirts:?}");
    let smallest = &shirts[0];
    println!("{smallest} of {}", order.len());
    shirts.push(String::from("medium"));
    println!("{}", shirts.len());
}
