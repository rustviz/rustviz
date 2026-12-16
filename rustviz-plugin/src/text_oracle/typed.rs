#[derive(Debug, Default)]
pub struct Mir {
    pub id: Option<u32>,
    pub function: String,
    pub args: u32,
    pub numbered: BTreeMap<u32, String>,
    pub names: BTreeMap<u32, String>,
    pub guards: BTreeSet<u32>,
    pub tied: BTreeSet<(u32, String)>,
    pub bindings: BTreeMap<u32, Binding>,
    pub parts: BTreeSet<u32>,
    pub capture: Option<String>,
    pub closure_body: bool,
    pub drop_fields: BTreeMap<(u32, u32), String>,
    pub breaks: Vec<(u32, u32, u32, String)>,
    pub slice_refs: BTreeSet<u32>,
    pub referent_fields: BTreeMap<(u32, u32), String>,
    pub layouts: BTreeSet<u32>,
    pub components: BTreeMap<(u32, Vec<usize>), (String, bool, bool)>,
    pub mutable: BTreeSet<u32>,
    pub ref_types: BTreeMap<u32, String>,
    pub input_refs: BTreeSet<u32>,
    pub targets: BTreeMap<u32, bool>,
    pub options: BTreeSet<u32>,
    pub strings: BTreeMap<u32, String>,
    pub param_drop: BTreeSet<u32>,
    pub needs_drop: BTreeSet<u32>,
    pub resource: BTreeSet<u32>,
    pub refs: BTreeSet<u32>,
    pub derived: BTreeSet<(u32, Loc)>,
    pub indirect: BTreeSet<Loc>,
    pub exposed: BTreeMap<u32, BTreeSet<Loc>>,
    pub bools: BTreeSet<u32>,
    pub imaginary: BTreeMap<u32, u32>,
    pub steps: BTreeMap<Loc, Step>,
}

#[derive(Debug)]
pub struct Binding {
    pub mutable: bool,
    pub copy: bool,
    pub resource: bool,
}

#[derive(Debug)]
pub struct Input {
    pub index: usize,
    pub mode: String,
    pub local: u32,
    pub path: String,
    pub ty: String,
}

#[derive(Debug, Default)]
pub struct Step {
    pub format_macro: Option<String>,
    pub direct_ref: bool,
    pub frozen_ref: bool,
    pub tuple: bool,
    pub product: bool,
    pub slice_iter: bool,
    pub iterator_next: bool,
    pub for_next: bool,
    pub method: bool,
    pub auto_receiver: bool,
    pub local_call: Option<u32>,
    pub string_deref: bool,
    pub constructor: Option<String>,
    pub elaborated_fields: BTreeMap<Vec<usize>, u32>,
    pub guarded_fields: BTreeMap<Vec<usize>, u32>,
    pub elaborated: Option<(u32, bool)>,
    pub variant_fields: BTreeMap<(usize,usize),(u32,u32,u32)>,
    pub box_destructor: Option<u32>,
    pub box_fields: BTreeMap<Vec<usize>, (u32,bool,u32)>,
    pub unwind_drops: BTreeMap<(u32, u32), (u32, u32)>,
    pub vec_macro: bool,
    pub vec_list: bool,
    pub mem_drop: bool,
    pub into_iter: Option<u32>,
    pub result_iter: bool,
    pub ignores_input: bool,
    pub operation: String,
    pub dest: Option<(u32, String, String)>,
    pub inputs: Vec<Input>,
    pub stmt: String,
    pub value: Option<u128>,
    pub literals: BTreeMap<usize, u128>,
    pub field_name: Option<String>,
    pub tested_place: Option<(u32, String)>,
    pub flag: String,
    pub fields: Vec<(u32, u32)>,
    pub written: Option<String>,
    pub projection: Option<(u32, String)>,
    pub may_unwind: bool,
    pub parts: Vec<(u32, String, String)>,
    pub operands: Vec<(u32, String, String)>,
    pub defs: BTreeSet<u32>,
    pub uses: BTreeSet<u32>,
    pub span: (u32, u32),
    pub origin: (u32, u32),
    pub expansion: bool,
    pub switch_source: String,
    pub fork: Option<u32>,
}

impl Mir {
    pub fn ingest(&mut self, line: &str) {
        let mut f = line.split(' ');
        let tag = f.next().unwrap();
        let num = |s: &str| s.parse::<u32>().unwrap();
        let a = num(f.next().unwrap());
        if tag == "N" {
            let ident = f.next().unwrap();
            self.names.insert(a, ident.to_owned());
            if let Some(depth) = f.next().filter(|d| *d != "1") {
                let suffix: String = depth.bytes().map(|n| char::from_u32(0x2080 + u32::from(n - b'0')).unwrap()).collect();
                self.numbered.insert(a, format!("{ident}{suffix}"));
            }
            return;
        }
        let b = num(f.next().unwrap());
        let rest = |f: std::str::Split<'_, char>| f.collect::<Vec<_>>().join(" ");
        match tag {
            "H" => {
                self.id = Some(a);
                self.args = b;
                self.function = rest(f);
            }
            "TIED" => {
                self.tied.insert((a, rest(f)));
            }
            "CLOSURE_BODY" => self.closure_body = true,
            "DROP_FIELD" => {
                self.drop_fields.insert((a, b), rest(f));
            }
            "CAPTURE_NAME" => self.capture = Some(rest(f)),
            "BREAK" => self.breaks.push((a, b, num(f.next().unwrap()), rest(f))),
            "SLICE_REF" => {
                self.slice_refs.insert(a);
            }
            "REFERENT_FIELD" => {
                self.referent_fields.insert((a, b), rest(f));
            }
            "PARAM_DROP" => {
                self.param_drop.insert(a);
            }
            "NEEDS_DROP" => {
                self.needs_drop.insert(a);
            }
            "OPTION" => {
                self.options.insert(a);
            }
            "STRINGS" => {
                self.strings.insert(a, rest(f));
            }
            "LAYOUT" => {
                self.layouts.insert(a);
            }
            "COMPONENT" => {
                let resource = f.next() == Some("1");
                let path = f.next().unwrap().split('.').skip(1).map(|i| i.parse().unwrap()).collect();
                self.components.insert((a, path), (rest(f), b != 0, resource));
            }
            "BIND" => {
                self.bindings.insert(a, Binding {
                    mutable: b != 0,
                    copy: f.next() == Some("1"),
                    resource: f.next() == Some("1"),
                });
            }
            "INPUT_REF" => { self.input_refs.insert(a); }
            "TARGET" => { self.targets.insert(a, b != 0); }
            "REF" => {
                if b != 0 {
                    self.mutable.insert(a);
                }
                if f.next() == Some("1") {
                    self.resource.insert(a);
                }
                self.ref_types.insert(a, rest(f));
            }
            "DERIVED" => {
                self.derived.insert((num(f.next().unwrap()), (a, b)));
            }
            "Y" => {
                self.indirect.insert((a, b));
            }
            "X" => {
                self.exposed.entry(num(f.next().unwrap())).or_default().insert((a, b));
            }
            "T" => {
                if b != 0 {
                    self.refs.insert(a);
                }
                if f.next() == Some("1") {
                    self.bools.insert(a);
                }
                if f.next() == Some("1") { self.guards.insert(a); }
            }
            "I" => {
                self.imaginary.insert(a, b);
            }
            _ => {
                let s = self.steps.entry((a, b)).or_default();
                match tag {
                    "FOR_NEXT" => s.for_next = true,
                    "NEXT" => s.iterator_next = true,
                    "SLICE" => s.slice_iter = true,
                    "LOCAL" => s.local_call = Some(num(f.next().unwrap())),
                    "FORK" => s.fork = Some(num(f.next().unwrap())),
                    "MEM_DROP" => s.mem_drop = true,
                    "VEC_MACRO" => s.vec_macro = true,
                    "VEC_LIST" => s.vec_list = true,
                    "CONSTRUCTOR" => s.constructor = Some(rest(f)),
                    "GUARDED_FIELD" | "ELABORATED_FIELD" => {
                        let block = num(f.next().unwrap());
                        let path = f.next().unwrap().split('.').skip(1).map(|i| i.parse().unwrap()).collect();
                        if tag == "GUARDED_FIELD" { s.guarded_fields.insert(path, block); }
                        else { s.elaborated_fields.insert(path, block); }
                    }
                    "VARIANT_DROP" => {
                        let mut next = || num(f.next().unwrap());
                        s.variant_fields.insert((next() as usize,next() as usize),(next(),next(),next()));
                    }
                    "BOX_DESTRUCTOR" => s.box_destructor = Some(num(f.next().unwrap())),
                    "BOX_FIELD" => {
                        let block=num(f.next().unwrap());
                        let ptr=num(f.next().unwrap());
                        let flag=f.next()==Some("1");
                        let path=f.next().unwrap().split('.').skip(1).map(|i|i.parse().unwrap()).collect();
                        s.box_fields.insert(path,(block,flag,ptr));
                    }
                    "UNWIND_DROP" => {
                        let mut next = || num(f.next().unwrap());
                        s.unwind_drops.insert((next(), next()), (next(), next()));
                    }
                    "ELABORATED" => {
                        s.elaborated = Some((num(f.next().unwrap()), f.next() == Some("1")))
                    }
                    "STRING_DEREF" => s.string_deref = true,
                    "METHOD" => s.method = true,
                    "AUTO_RECEIVER" => s.auto_receiver = true,
                    "TUPLE" => s.tuple = true,
                    "PRODUCT" => s.product = true,
                    "DIRECT_REF" => s.direct_ref = true,
                    "FROZEN_REF" => s.frozen_ref = true,
                    "FORMAT" => s.format_macro = Some(rest(f)),
                    "ITER" => {
                        s.into_iter = Some(num(f.next().unwrap()));
                        s.result_iter = f.next() == Some("1");
                    }
                    "O" => s.inputs.push(Input {
                        index: num(f.next().unwrap()) as usize,
                        mode: f.next().unwrap().into(),
                        local: num(f.next().unwrap()),
                        path: f.next().unwrap().into(),
                        ty: f.next().unwrap().into(),
                    }),
                    "G" => {
                        s.dest = Some((num(f.next().unwrap()), f.next().unwrap().into(), f.next().unwrap().into()));
                        s.operation = rest(f);
                    }
                    "A" => s.fields.push((num(f.next().unwrap()), num(f.next().unwrap()))),
                    "L" => s.written = Some(rest(f)),
                    "J" => s.projection = Some((num(f.next().unwrap()), rest(f))),
                    "INT" => { s.literals.insert(num(f.next().unwrap()) as usize, f.next().unwrap().parse().unwrap()); }
                    "FIELD" => s.field_name = Some(rest(f)),
                    "TEST" => s.tested_place = Some((num(f.next().unwrap()), rest(f))),
                    "C" => s.value = f.next().unwrap().parse().ok(),
                    "M" => s.stmt = rest(f),
                    "PART" => {
                        let l = num(f.next().unwrap());
                        let role = f.next().unwrap().to_owned();
                        let path = rest(f);
                        if path != "_" {
                            self.parts.insert(l);
                        }
                        s.parts.push((l, role, path));
                    }
                    "P" => {
                        let l = num(f.next().unwrap());
                        let role = f.next().unwrap().to_owned();
                        s.operands.push((l, role, rest(f)));
                    }
                    "F" => s.flag = rest(f),
                    "W" => s.may_unwind = true,
                    "D" => {
                        s.defs.insert(num(f.next().unwrap()));
                    }
                    "U" => {
                        s.uses.insert(num(f.next().unwrap()));
                    }
                    "S" => {
                        let mut n = || num(f.next().unwrap());
                        s.span = (n(), n());
                        s.origin = (n(), n());
                        s.expansion = n() != 0;
                        s.switch_source = rest(f);
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
}

// rustc can elide the BorrowIndex for an immutable reborrow of &T.
// Recover the *fresh* region from the assignment in the NLL MIR
// itself. Require an exact, whole-place Ref, including both local ids.
// The test driver reads this from its own -Zidentify-regions dump.
impl Step {
    pub fn shared_region(&self) -> Option<u32> {
        let [arg] = self.inputs.as_slice() else { return None };
        let (dest, path, _) = self.dest.as_ref()?;
        if self.operation != "ref" || !self.direct_ref || path != "_"
            || arg.path != "_*" || arg.mode != "shared" {
            return None;
        }
        self.stmt
            .strip_prefix(&format!("_{dest} = &'?"))?
            .strip_suffix(&format!(" (*_{});", arg.local))?
            .parse().ok()
    }
}
