struct Part { a: String, b: String }
struct Pair { left: Part, right: Part }
const fn make()->Part { Part{a:String::new(),b:String::new()} }
static ROOT:Pair=Pair{left:make(),right:make()};
fn f()->usize {
    ROOT.left.a.len()+ROOT.right.b.len()
}
fn g()->usize {
    let q=&ROOT.left;
    q.a.len()+ROOT.left.b.len()
}
fn h(p:Pair)->String { p.left.b }
static T:(String,String)=(String::new(),String::new());
fn tuple()->usize { T.0.len()+T.1.len() }
