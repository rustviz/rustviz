struct Key;
enum Item { A(Key,String), B(usize), C(Key,String), D(String), E(Key,Key,String) }
fn take(v:Item){
    let Item::A(k,_) = v else {return};
    drop(k);
}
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
fn mixed(v:Item) {
    if let Item::E(_,k,_)=v {drop(k)}
}
fn behind(v:Box<Item>){
    if let Item::A(k,_) = *v {drop(k)}
}
fn row(v:[(Key,String);2]){
    let [(k,_),_]=v;
    drop(k);
}
fn array(v:[(Key,String);3],c:bool){
    if c {let [(k,_),..]=v; drop(k)}
    else {let [..,(k,_)]=v; drop(k)}
}
fn mixed_parts(v:(Item,String)){
    if let Item::C(k,_)=v.0 {drop(k)}
}
