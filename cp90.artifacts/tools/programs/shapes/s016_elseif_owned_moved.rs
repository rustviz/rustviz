fn route(parcel: String, weight: u32, fast: &mut Vec<String>, slow: &mut Vec<String>) {
    if weight < 5 {
        fast.push(parcel);
    } else if weight < 50 {
        slow.push(parcel);
    } else {
        println!("{parcel} is too heavy");
    }
}
