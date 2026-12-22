// Each level names a larger type than the one before.
enum Nest<T> { End(T), More(Box<Nest<(T, T)>>) }

fn main() {
    let name = String::from("Ada");
    let nest = Nest::End(&name);
    let kept = nest;
    drop(kept);
}
