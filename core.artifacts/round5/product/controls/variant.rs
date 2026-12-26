struct K;
enum Pick { A(K,String),B, C{key:K,value:String} }
fn first(x:Pick) {
    if let Pick::A(key,_)=x {drop(key)}
}
fn exactly(x:Pick) {
    let Pick::C {key,..}=x else {return};
    drop(key);
}
fn options(o:Option<(K,String)>) {
    let Some((k,_))=o else {return};
    drop(k);
}
fn list(x:[(K,String);2]) {
    let [(k,_),_]=x;
    drop(k);
}
fn closure(p:(K,K,String)){
    let c=move || { let x=p; drop(x.0); };
    c();
}
