// shape: traits: a macro_rules! that writes an impl method returning a field reference (one-file control of CR03).
// Found by crtri (probes/src/n04b_macro_impl_onefile.rs).
macro_rules! mk_method {
    () => {
        fn get(&self) -> &String { let r = &self.x; r }
    };
}
struct Foo { x: String }
impl Foo { mk_method!(); }
fn main() {
    let f = Foo { x: String::from("a") };
    println!("{}", f.get());
}
