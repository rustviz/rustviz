struct Key;
enum Item { A(Key,String), B(usize), C(Key,String), D(String), E(Key,Key,String) }
fn pick(v:Item) {
    let (Item::A(k,_)|Item::C(k,_))=v else {return};
    drop(k);
}
fn known(v:Item) {
    match v {
        Item::A(k,_) => drop(k),
        Item::C(k,_) => drop(k),
        Item::E(k,_,_) => drop(k),
        _ => return
    }
}
fn main() {}

enum Either { Text(Key, String), Bytes(Key, Vec<u8>), Bare(Key), Empty }
fn types(v: Either) {
    let (Either::Text(k, _) | Either::Bytes(k, _)) = v else { return };
    drop(k);
}
fn partial(v: Either) {
    let (Either::Text(k, _) | Either::Bare(k)) = v else { return };
    drop(k);
}
// Both the failing return and the successful scope end land on v's dot.
fn same_row(v: Either) { let (Either::Text(k, _) | Either::Bare(k)) = v else { return }; drop(k); }
