#![allow(unused)]

struct Inbox {
    old: Vec<usize>,
    new: Vec<usize>,
}

impl Inbox {
    fn record(&mut self, n: usize) {
        self.new.push(n);
    }

    fn add(&mut self) {
        let earlier = &self.old;
        let now = &self.new;
        self.new.push(now.len());
        let remaining = earlier.len();
    }

    fn total(&self) -> usize {
        self.old.len() + self.new.len()
    }

    fn both(&mut self) {
        let all = &*self;
        self.new.push(all.total());
    }
}

fn pending(r: &mut Inbox) {
    let old = &mut r.old;
    r.new.push({
        let view = &r.new;
        view.len()
    });
    old.push(1);
}

fn whole(mut inbox: Inbox) {
    let r = &inbox;
    let old = &r.old;
    inbox.record(old.len());
}

fn call(r: &mut Inbox) {
    let n = &r.new;
    let m = &r.old;
    r.record(n.len() + m.len());
}
