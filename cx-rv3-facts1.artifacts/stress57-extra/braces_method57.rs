fn main() {
    let mut v=Vec::new();
    let x=String::from("input");
    { &mut v }.insert(0,{x});
    let a=String::from("a");
    <Vec<String>>::insert(&mut v,1,{a});
    let b=String::from("b");
    (v).insert(1, { let first=v[0].to_owned();drop(first); b });
    let i = 1;
    let c=String::from("c");
    (v).insert(*&i,{c});
    println!("{:?}",v);
}
