fn deliver(parcel: String, address: Option<String>) -> Result<String, String> {
    let Some(street) = address else {
        println!("no address");
        return Err(parcel);
    };
    let label = format!("{parcel} to {street}");
    println!("{label}");
    Ok(label)
}
