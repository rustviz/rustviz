struct Parcel {
    label: Option<String>,
    weight: u32,
}
fn ship(parcel: Parcel) -> String {
    let Some(label) = parcel.label else {
        return format!("no label, {}kg", parcel.weight);
    };
    if parcel.weight > 20 {
        return String::from("too heavy");
    }
    label
}
fn main() {
    let p = Parcel { label: Some(String::from("Oslo")), weight: 5 };
    println!("{}", ship(p));
}
