struct Key;
enum Item { A(Key,String), B(usize), C(Key,String), D(String), E(Key,Key,String) }
fn behind(v:Box<Item>){
    if let Item::A(k,_) = *v {drop(k)}
}
