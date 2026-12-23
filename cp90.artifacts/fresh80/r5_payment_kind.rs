enum Payment {
    Cash(u32),
    Card(String),
    Voucher { code: String, value: u32 },
}

fn describe(payment: Payment) -> String {
    match payment {
        Payment::Cash(amount) => format!("{} in cash", amount),
        Payment::Card(number) => {
            let last = &number[number.len() - 4..];
            format!("card ending in {}", last)
        }
        Payment::Voucher { code, value } => format!("voucher {} worth {}", code, value),
    }
}

fn main() {
    let card = Payment::Card(String::from("4000123412341234"));
    println!("{}", describe(card));
    println!("{}", describe(Payment::Cash(20)));

    let code = String::from("SPRING");
    let voucher = Payment::Voucher { code, value: 15 };
    println!("{}", describe(voucher));
}
