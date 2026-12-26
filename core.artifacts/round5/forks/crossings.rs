fn from_two(c:bool,s:&String,t:&String)->usize {
    let r=if c {s} else {&*t};
    r.len()
}
fn from_places(c:bool,s:String,t:String)->usize {
    let a;
    (a, _)='b: {
        if c {break 'b (s, 1);}
        (t, 2)
    };
    a.len()
}
fn directions(c:bool,x:&mut String,y:&mut String){
    let r=if c {&mut *x} else {&mut *y};
    r.clear();
}
fn names(c:bool,a:&u32,b:&u32)->u32 {
    let r=if c {a} else {b};
    *r
}
fn opaque(c:bool,s:String)->String {
    let t=if c {String::new()} else {s.clone()};
    t
}
fn reached(a:String,c:bool) {
    let t;
    if let _=a && { t=a; c } {}
    let n=1;
}
