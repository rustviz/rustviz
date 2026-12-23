struct Invoice {
    prices: Vec<u32>,
    total: u32,
}

fn add_up(invoice: &mut Invoice) {
    for price in &invoice.prices {
        invoice.total += price;
    }
    invoice.prices.clear();
    println!("total {}", invoice.total);
}
