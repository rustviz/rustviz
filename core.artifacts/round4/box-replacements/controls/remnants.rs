struct Parcel { tea: String, bag: Vec<i32>, number: i32 }
fn survives(mut b: Box<Parcel>, new: Box<Parcel>) {
    let x = b.tea;
    /* survives */
    b = new;
}
fn all_gone(mut b: Box<Parcel>, new: Box<Parcel>) {
    let x = b.tea;
    let y = b.bag;
    /* all_gone */
    b = new;
}
fn both(mut b: Box<(String, String, String)>, new: Box<(String, String, String)>) {
    let x = b.1;
    /* both */
    b = new;
}
fn some(mut b: Box<(String, String)>, side: bool, new: Box<(String, String)>) {
    if side { drop(b.0); } else { drop(b.1); }
    /* some */
    b = new;
}
fn half(mut b: Box<(String, String)>, side: bool, new: Box<(String, String)>) {
    if side { drop(b.0); }
    /* half */
    b = new;
}
