pub struct Pair {a:String,b:String}
pub fn one(mut p:Pair,other:Pair,c:bool)->Pair{
    p=if c {Pair{a:String::new(),..p}} else {other};
    p
}
pub fn split(mut p:Pair,c:bool)->Pair{
    p=if c {Pair{a:String::new(),..p}} else {Pair{b:String::new(),..p}};
    p
}
pub fn exact(mut p:Pair, a:String)->Pair{
    p=Pair{a,..p};
    p
}
pub fn named(mut p:Pair, a:String)->Pair{
    p=Pair{a,b:p.b};
    p
}
pub fn distant(p:Pair,a:String)->Pair{
    let q=Pair{a,..p};
    q
}
