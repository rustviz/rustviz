struct Key;
enum Item { A(Key,String), B(usize), C(Key,String), D(String), E(Key,Key,String) }
fn take(v:Item){
    let Item::A(k,_) = v else {return};
    drop(k);
}
