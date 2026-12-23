pub struct Record(String);
    impl Record { pub fn inner(&mut self) -> &mut String { &mut self.0 } }
    pub fn held(mut refs: Vec<&mut Record>) {
        let held = refs[0].inner();
        held.push('z');
        refs[1].0.push('x');
    }
