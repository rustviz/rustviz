#![allow(unused)]

struct Parcel {
    address: (String, String),
    code: u32,
}

fn show(s: &String) {}

fn send(mut parcel: Parcel) -> Parcel {
    let street = parcel.address.0;
    let city = &parcel.address.1;
    parcel.address.0 = street;
    show(city);
    parcel
}

fn return_to_sender(mut parcel: Parcel, next: (String, String)) {
    let street = parcel.address.0;
    parcel.address = next;
    println!("{}", parcel.address.0);
}

fn attach(parcel: &mut Parcel, name: String) {
    let city = &mut parcel.address.1;
    parcel.address.0 = name;
    city.push('!');
}

fn package(pair: (String, String)) -> Parcel {
    Parcel {
        address: pair,
        code: 5,
    }
}

fn unpack(p: Parcel) -> (String, String) {
    p.address
}

fn forward(mut parcels: (Parcel, Parcel)) {
    let city = &mut parcels.0.address.1;
    parcels.1.address.0 = parcels.0.address.0;
    city.push_str("!");
}
