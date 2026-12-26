struct Key;
enum Item { A(Key,String), B(usize), C(Key,String), D(String), E(Key,Key,String) }
fn array(v:[(Key,String);3],c:bool){
    if c {let [(k,_),..]=v; drop(k)}
    else {let [..,(k,_)]=v; drop(k)}
}
