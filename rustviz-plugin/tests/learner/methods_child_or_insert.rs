struct Folder {
    name: String,
    folders: Vec<Folder>,
}
impl Folder {
    fn new(name: &str) -> Folder {
        Folder { name: name.to_string(), folders: Vec::new() }
    }
    fn child(&mut self, name: &str) -> &mut Folder {
        if let Some(i) = self.folders.iter().position(|f| f.name == name) {
            return &mut self.folders[i];
        }
        self.folders.push(Folder::new(name));
        self.folders.last_mut().unwrap()
    }
}
fn main() {
    let mut root = Folder::new("/");
    let mut here = &mut root;
    for part in "usr/bin".split('/') {
        here = here.child(part);
    }
    here.name.push_str(" (here)");
    println!("{} {}", root.name, root.folders.len());
}
