#![allow(unused)]

struct Parcel {
    address: String,
    paid: bool,
}

enum List {
    End,
    More(Parcel, Box<List>),
}

fn see(p: &Parcel, q: Parcel) -> Parcel {
    q
}

fn replace(mut x: Parcel, y: Parcel) -> Parcel {
    x = see(&x, {
        let message = String::from("packing");
        y
    });
    x
}

fn pack(p: Parcel) -> Box<Parcel> {
    Box::new(p)
}

fn send(p: Parcel, next: Option<List>, mut bag: Vec<Parcel>) {
    let boxed = pack(p);
    let r = &boxed;
    let last = r;
    bag = Vec::new();
    let saved = next;
    saved;
}

fn pairs(mut p: (String, Parcel), q: (String, Parcel)) {
    p = q;
    p;
}
