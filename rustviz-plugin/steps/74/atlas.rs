#![allow(unused)]

struct Address {
    street: String,
    city: String,
}

struct User {
    address: Address,
    name: String,
}

struct Atlas {
    north: User,
    south: User,
}

fn addresses(mut atlas: Atlas) {
    let north = &mut atlas.north.address.street;
    let south = &mut atlas.south.address.street;
    north.push('!');
    south.push('?');
}

fn redirect(mut atlas: Atlas, address: Address) {
    let street = atlas.north.address.street;
    atlas.north.address = atlas.south.address;
    atlas.south.address = address;
    let user = atlas.north;
}

fn entries(atlas: Atlas) {
    let street = atlas.north.address.street;
    let name = atlas.south.name;
}

fn send(atlas: &mut Atlas, next: Address) {
    let city = &atlas.south.address.city;
    atlas.north.address = next;
    println!("{city}");
}

fn route(atlas: &mut Atlas) {
    let north = &mut atlas.north;
    let street = &mut north.address.street;
    let city = &atlas.south.address.city;
    street.push_str(" Rd");
    println!("{city}");
}

fn saved(mut atlas: Atlas) {
    let city = { &mut atlas.south.address.city };
    atlas.north.address.city = String::new();
    city.push('!');
}

fn letter(name: &String) -> char {
    'X'
}

fn waiting(atlas: &mut Atlas) {
    let before = &atlas.north.address.street;
    let other = &atlas.north.address.city;
    atlas.north.address.street.push(letter(before));
    println!("{other}");
}

fn print(atlas: &Atlas) {
    println!(
        "{} {}",
        (*atlas).north.address.street,
        atlas.south.address.city
    );
}
