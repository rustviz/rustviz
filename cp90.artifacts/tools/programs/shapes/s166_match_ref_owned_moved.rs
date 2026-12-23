fn sort_mail(address: &Result<String, u32>, letter: String, sent: &mut Vec<String>) {
    match address {
        Ok(street) => {
            println!("to {street}");
            sent.push(letter);
        }
        Err(code) => println!("error {code} for {letter}"),
    }
    println!("{} sent", sent.len());
}
