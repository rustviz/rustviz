struct Key;
enum Item { A(Key,String), B(usize), C(Key,String), D(String), E(Key,Key,String) }
fn known(v:Item) {
    match v {
        Item::A(k,_) => drop(k),
        Item::C(k,_) => drop(k),
        Item::E(k,_,_) => drop(k),
        _ => return
    }
}
