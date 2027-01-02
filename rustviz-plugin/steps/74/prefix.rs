#![allow(unused)]

struct Address {
    town: String,
    zip: u32,
}

struct File {
    from: Address,
    to: Address,
}

fn mail(mut file: File, address: Address) {
    let zip = &file.to.zip;
    let other = &file.from.zip;
    let city = file.to.town;
    file.to = address;
    let n = *other;
    let m = file.to.zip;
}

fn home(file: File) {
    let z = &file.from.zip;
    let city = file.from.town;
    let n = *z;
}

fn restore(mut file: File, next: Address) {
    let z = &file.from.zip;
    let city = file.from.town;
    file.from = next;
}

fn give(mut file: File) {
    let city = file.to.town;
    let n = file.to.zip;
    file.to.town = file.from.town;
    let new = file.to;
}

fn give_back(mut file: File, next: Address) {
    let old = &mut file.to;
    file.to.town = String::from("Bern");
    file.to = next;
}

fn initials(file: &File) {
    let z = &file.from.zip;
    let n = file.to.zip;
    let m = *z;
}
