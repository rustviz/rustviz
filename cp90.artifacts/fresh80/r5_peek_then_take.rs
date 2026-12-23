fn main() {
    let parcel = Some(String::from("books"));

    if let Some(content) = &parcel {
        println!("The parcel holds {}", content);
    }

    if let Some(content) = parcel {
        let label = content + " (opened)";
        println!("{}", label);
    } else {
        println!("Nothing arrived");
    }
}
