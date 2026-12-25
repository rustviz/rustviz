//! Count raw types that cross an interface. Bodies, local variables,
//! attributes, comments and test examples cannot affect these counts.
//! Include restricted pub and nested type arguments. Include public
//! fields even when the containing module isn't re-exported.
use std::{collections::BTreeMap, fs, path::Path};
use syn::{
    visit::{self, Visit},
    File, ImplItem, Item, TypePath, Visibility,
};

#[derive(Default)]
struct Counts([usize; 3]);
impl<'a> Visit<'a> for Counts {
    fn visit_type_path(&mut self, p: &'a TypePath) {
        if let Some(leaf) = p.path.segments.last() {
            match leaf.ident.to_string().as_str() {
                "String" => self.0[0] += 1,
                "str" => self.0[1] += 1,
                "usize" => self.0[2] += 1,
                _ => (),
            }
        }
        visit::visit_type_path(self, p);
    }
}

fn public(v: &Visibility) -> bool {
    !matches!(v, Visibility::Inherited)
}
fn count(file: &File) -> [usize; 3] {
    let mut counter = Counts::default();
    for item in &file.items {
        match item {
            Item::Fn(i) if public(&i.vis) => counter.visit_signature(&i.sig),
            Item::Impl(i) => {
                for a in &i.items {
                    match a {
                        ImplItem::Fn(m) if i.trait_.is_some() || public(&m.vis) => {
                            counter.visit_signature(&m.sig)
                        }
                        ImplItem::Type(t) if i.trait_.is_some() || public(&t.vis) => {
                            counter.visit_type(&t.ty)
                        }
                        _ => (),
                    }
                }
            }
            Item::Struct(i) => {
                for f in &i.fields {
                    if public(&f.vis) {
                        counter.visit_type(&f.ty)
                    }
                }
            }
            Item::Enum(i) if public(&i.vis) => {
                for v in &i.variants {
                    counter.visit_fields(&v.fields)
                }
            }
            Item::Type(i) if public(&i.vis) => counter.visit_type(&i.ty),
            Item::Trait(i) if public(&i.vis) => {
                for a in &i.items {
                    if let syn::TraitItem::Fn(m) = a {
                        counter.visit_signature(&m.sig)
                    }
                }
            }
            _ => (),
        }
    }
    counter.0
}

fn scan(root: &Path, dir: &Path, out: &mut BTreeMap<String, [usize; 3]>) {
    for item in fs::read_dir(dir).unwrap() {
        let path = item.unwrap().path();
        if path.is_dir() {
            scan(root, &path, out);
            continue;
        }
        if !path.extension().is_some_and(|x| x == "rs") {
            continue;
        }
        let file = syn::parse_file(&fs::read_to_string(&path).unwrap()).unwrap();
        out.insert(
            path.strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/"),
            count(&file),
        );
    }
}

#[test]
fn counts_signatures_and_fields_only() {
    let sample = syn::parse_file(
        r#"
      struct S(pub Vec<(String,usize)>, String);
      pub enum E { A(Option<usize>), B{what:String} }
      pub(super) fn f(a:&'a str)->Option<usize>{let hidden:String; todo!()}
      impl S {pub fn label(&self)->&str{todo!()} fn hidden()->String{todo!()}}
    "#,
    )
    .unwrap();
    assert_eq!(count(&sample), [2, 2, 3]);
}

#[test]
fn public_signatures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut report = "file\tString\tstr\tusize\n".to_owned();
    let mut counts = BTreeMap::new();
    for name in ["words/src", "src/drawing", "page/src"] {
        let dir = root.join(name);
        if dir.is_dir() {
            scan(root, &dir, &mut counts);
        }
    }
    for (file, [string, slice, index]) in counts {
        report.push_str(&format!("{file}\t{string}\t{slice}\t{index}\n"));
    }
    if let Some(path) = std::env::var_os("RV_SURFACE_REPORT") {
        fs::write(path, report).unwrap()
    }
}
