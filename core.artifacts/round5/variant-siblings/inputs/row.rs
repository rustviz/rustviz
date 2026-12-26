struct Key;
enum Item { A(Key,String), B(usize), C(Key,String), D(String), E(Key,Key,String) }
fn row(v:[(Key,String);2]){
    let [(k,_),_]=v;
    drop(k);
}
