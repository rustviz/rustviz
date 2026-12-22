struct Wallet {
    card: Option<String>,
    cash: u32,
}

fn pay(wallet: &mut Wallet, price: u32) -> Result<(), String> {
    if let Some(card) = &wallet.card {
        println!("paid by {card}");
        return Ok(());
    }
    if wallet.cash < price {
        return Err(format!("missing {}", price - wallet.cash));
    }
    wallet.cash -= price;
    Ok(())
}

fn main() {
    let mut wallet = Wallet { card: Some(String::from("visa")), cash: 10 };
    println!("{:?}", pay(&mut wallet, 7));
    wallet.card = None;
    println!("{:?}", pay(&mut wallet, 7));
    println!("{:?}", pay(&mut wallet, 7));
}
