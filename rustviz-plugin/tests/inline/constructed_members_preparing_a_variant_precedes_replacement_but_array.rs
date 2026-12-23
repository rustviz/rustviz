struct Plain { code: u32 }
fn f() {
    let parcel = Box::new(Plain { code: 41 });
    drop(parcel);
}
