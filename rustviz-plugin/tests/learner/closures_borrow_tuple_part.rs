fn main() {
    let mut basket = (String::from("Ana"), vec![3, 4]);
    let mut put = |n| basket.1.push(n);
    put(5);
    let owner = &basket.0;
    put(6);
    println!("{owner}");
    basket.0 = String::from("Bo");
    let (name, numbers) = basket;
    println!("{name} has {numbers:?}");
}
