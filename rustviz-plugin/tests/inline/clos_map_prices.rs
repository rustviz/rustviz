fn main() {
    let prices = vec![10.0, 24.5, 3.2];
    let tax = 0.08;

    let with_tax: Vec<f64> = prices.iter().map(|price| price * (1.0 + tax)).collect();
    let total: f64 = with_tax.iter().sum();

    println!("{} prices", prices.len());
    println!("Prices: {:?}", prices);
    println!("With tax: {:?}", with_tax);
    println!("Total: {:.2}", total);
}
