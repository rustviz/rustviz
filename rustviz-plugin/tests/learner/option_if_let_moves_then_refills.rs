fn main() {
    let mut parcel = Some(String::from("vase"));
    for day in 1..4 {
        if day == 2 {
            if let Some(content) = parcel {
                println!("delivered {content}");
            }
            parcel = None;
        }
        match &parcel {
            Some(content) => println!("day {day}: holding {content}"),
            None => println!("day {day}: nothing"),
        }
    }
}
