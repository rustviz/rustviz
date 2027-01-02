#![allow(unused)]

struct Entry { value: String }
struct Hidden(&'static str);
enum Either { Good, Other(Hidden) }
struct Cycle(Box<Cycle>);
enum Empty {}
struct Custom;
impl Drop for Custom {
    fn drop(&mut self) {}
}
struct Wrapper<T>(T);

fn valid(x: Option<Entry>) -> Option<Entry> { x }
fn parts(x: Entry) -> String { x.value }
fn pattern(Entry { value }: Entry) {}
fn nested(x: Vec<Option<&String>>) {}
fn inside(x: Either) {}
fn infinite(x: Cycle) {}
fn uninhabited(x: Vec<Empty>) {}
fn custom(x: Box<Custom>) {}
fn generic(x: Wrapper<String>) {}
fn external(x: std::mem::ManuallyDrop<Entry>) {}
fn allocated(b: Box<Entry>) -> Entry { *b }
fn after(x: Entry) { let r = &x; }

struct Stub;
fn forever() -> Stub { loop {} }
fn without_names() { forever(); }
