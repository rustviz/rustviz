pub struct Row { pub left: String, pub right: String }
        fn edit(s: &mut String) { s.push('!'); }
        pub fn fields(mut rows: Vec<Row>) {
            edit(&mut rows[0].right); edit(&mut rows[1].left);
        }
        pub fn computed(mut rows: Vec<Row>, mut i: usize) {
            i += 1;
            edit(&mut rows[i].right);
        }
        pub fn pass_mut<'a>(p: &'a mut String) -> &'a mut String { p }
        pub fn retained(mut rows: Vec<Row>) {
            let r = pass_mut(&mut rows[0].right);
            r.push('p');
        }
