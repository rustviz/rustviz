static NAME: String=String::new();
pub fn read() -> usize {
    NAME.len()
}

static SOURCE: &str="rust";
fn text() -> &'static str { SOURCE }
static VALUE: usize=make();
const fn make()->usize { 1 }
fn digit()->usize { VALUE }

const TEXT:String=String::new();
fn body()->String { TEXT }
struct S;
impl S { const OTHER: String=String::new(); }
fn assoc()->String { S::OTHER }

static PAIR: (usize,String)=(make(),String::new());
fn nested()->usize { PAIR.1.len() }
static ONLY: String=String::new();

static mut CHANGED:usize=0;
fn address()->*mut usize { &raw mut CHANGED }

static PART: Option<String>=Some(String::new());
fn option()->bool { PART.is_some() }
static TWO: usize= { let s=VALUE; s+1 };
fn use_two()->usize { TWO }
