struct Key;
enum Item { A(Key,String), B(usize), C(Key,String), D(String), E(Key,Key,String) }
fn pick(v:Item) {
    let (Item::A(k,_)|Item::C(k,_))=v else {return};
    drop(k);
}
