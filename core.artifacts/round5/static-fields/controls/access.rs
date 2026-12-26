struct Row { count:u32, label:String }
static TABLE:Row=Row{count:3,label:String::new()};
fn see(){
    let c=TABLE.count;
    let n=&TABLE.label;
    drop((c,n));
}
static COUNT:u32=1;
fn hold(){
    let r=&COUNT;
    let x=COUNT;
    drop((x,r));
}
static mut LOG: Vec<String>=Vec::new();
fn replace(v:Vec<String>){
    unsafe { LOG=v; }
}
static mut N:usize=0;
fn change(){
    unsafe { N=5; }
}
static TEXT:&str="rust";
fn part()->&'static str { TEXT }
static DOUBLE: &&str=&"one";
fn twice()->&'static str { DOUBLE }
static WORDS:&[String;2]=&[String::new(),String::new()];
fn indexed()->usize { WORDS[1].len() }
static mut CELL:Row=Row{count:1,label:String::new()};
fn edit(v:String) {
    unsafe { CELL.label=v; }
}
