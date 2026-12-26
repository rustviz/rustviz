pub fn field(c:bool,m:String,mut y:(String,String))->(String,String){
    y.0=if c {y.0} else {m};
    y
}
pub fn inner(c:bool,m:String,mut y:(String,String))->(String,String){
    y.0=if c {m} else {y.0};
    y
}
pub fn copy(c:bool,m:i32,mut y:i32)->i32{
    y=if c {y} else {m};
    y
}
pub fn shared<'a>(c:bool,m:&'a String,mut y:&'a String)->&'a String{
    y=if c {y} else {m};
    y
}
pub fn exclusive<'a>(c:bool,m:&'a mut String,mut y:&'a mut String)->&'a mut String{
    y=if c {y} else {m};
    y
}
pub fn named(c:bool,m:String,mut y:String)->String{
    let t=if c {y} else {m};
    y=t;
    y
}
pub fn absent(c:bool,m:String,mut y:String)->String{
    if c { y=m; }
    y
}
pub fn intervals(c:bool,m:String,mut y:String)->String{
    y=if c { y } else { m };
    y=y;
    y
}
pub fn pair(c:bool,mut y:String, mut z:String)->(String,String) {
    (y,z)=if c {(y,z)} else {(z,y)};
    (y,z)
}
