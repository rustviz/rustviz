struct Key;
enum Item { A(Key,String), B(usize), C(Key,String), D(String), E(Key,Key,String) }
fn mixed_parts(v:(Item,String)){
    if let Item::C(k,_)=v.0 {drop(k)}
}
