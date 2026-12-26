pub fn choose(c:bool,m:String,mut y:String)->String{
    y=if c { y } else { m };
    y
}
pub fn tall(c:bool,m:String,mut y:String)->String{
    y=if c {
        y
    } else {
        m
    };
    y
}
pub fn fallback(c:bool,m:String,mut y:String)->String{
    y=if c { m } else { y };
    y
}
pub fn decision(c:u8,m:String,mut y:String)->String{
    y=match c {0=>m,1=>y,_=>String::new()};
    y
}
pub fn both(c:bool,mut y:String)->String{
    y=if c { y } else { y };
    y
}
pub fn twice(mut y:String)->String{
    y=y; y=y;
    y
}
pub fn change(c:bool,m:String,mut y:String)->String{
    y=if c { y=m; y } else { y };
    y
}
pub fn twice_one(c:bool,m:String,mut y:String)->String{
    y=if c { y } else { m }; y=y;
    y
}
pub fn together(c:bool,m:String,mut y:String)->String{
    y=if c { y=y; y } else { m };
    y
}
