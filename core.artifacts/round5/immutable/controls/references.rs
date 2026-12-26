use std::cell::RefCell;
fn from_name(s:&String)->usize { s.len() }
fn from_number(n:&u32)->u32 { *n }
fn from_mut(s:&mut String) { s.clear() }
fn from_inner(cell:&RefCell<String>){ cell.borrow_mut().clear() }
fn from_two_levels(p:&&String)->usize { p.len() }
fn from_list(xs:&[String])->usize { xs[0].len() }
fn from_pair(v:&(String,u32))->u32 { v.1 }
fn copy_field(v:&(String,u32))->&String { &v.0 }
fn change<'a>(mut r:&'a String, next:&'a String)->usize {
    let a=r.len();
    r=next;
    a+r.len()
}
static WORDS:&[String;2]=&[String::new(),String::new()];
fn indexed()->usize { WORDS[1].len() }
