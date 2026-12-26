struct Key;
enum Item { A(Key,String), B(usize), C(Key,String), D(String), E(Key,Key,String) }
fn mixed(v:Item) {
    if let Item::E(_,k,_)=v {drop(k)}
}
