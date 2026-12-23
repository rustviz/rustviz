struct Batch { names: Vec<String>, size: usize }
impl Batch { fn show(self) { drop(self); } }
fn f() {
    Batch { names: vec![], size: 0 }.show();
}
