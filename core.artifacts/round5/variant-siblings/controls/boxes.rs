struct Key;
struct Item { number: Key, caption: String, rank: usize }
fn direct(p: Box<(Key,String)>) {drop(p.0);}
fn mentioned(p: Box<(Key,String)>) {drop(p.0); drop(&p.1);}
fn may(p: Box<Item>, c: bool) {if c {drop(p.number)}}
fn left(p: Box<(Key,Key,String)>, c: bool) {
    if c {drop(p.0)}else{drop(p.1)}
}
fn taken(p: Box<Item>, c: bool) {
    if c {drop(p.number)}else{drop(p)}
}
fn replace(mut p: Box<Item>, q: Box<Item>) {
    drop(p.number);
    p=q;
    drop(&p.rank);
}
fn all(p: Box<Item>){
    drop(p.number);
    drop(p.caption);
}
fn layer(p: Box<Box<Item>>) {
    drop(p.number);
}
fn both(p: Box<((Key,String),String)>) {
    drop(p.0.0);
}
fn plain(p: Box<(Key,i8)>) {drop(p.0);}
fn sub(mut p: Box<(Key,String)>, q:(Key,String)) {
    drop(p.0);
    *p=q;
}
fn unused(p:Box<Item>){drop(p.caption)}
