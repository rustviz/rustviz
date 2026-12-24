# Questions after switching to the written operations

100 questions drawn without replacement from 3855 review records. Seed 20261225. The numbers below are in draw order.

## 1. `rustviz-plugin/tests/learner/closures_move_vec.rs`

`banned@b4_p1@L4:dot:borrow+parameter`

> banned owns a Vec. deref reborrows banned immutably.

The judge reported “rustc rejects `let _ = &banned;` behind L4 (E0382)”.

```rust
   1  fn main() {
   2      let banned = vec![String::from("spam")];
   3      let label = String::from("mail");
   4      let allowed = move |word: &str| !banned.iter().any(|b| b == word);
   5      if allowed("hello") {
   6          println!("{label} ok");
   7      }
   8      let words = ["spam", "eggs"];
   9      let good: Vec<&&str> = words.iter().filter(|w| allowed(w)).collect();
  10      println!("{:?}", good);
```

## 2. `rustviz-plugin/tests/learner/threads_arc_clone_loop.rs`

`waiters@L9:call:pass_by_mutable_reference`

> push borrows waiters mutably until it returns.

The judge reported “the borrow of waiters goes on behind L9”.

```rust
   3
   4  fn main() {
   5      let menu = Arc::new(vec![String::from("soup"), String::from("pie")]);
   6      let mut waiters = Vec::new();
   7      for table in 1..=2 {
   8          let copy = Arc::clone(&menu);
   9          waiters.push(thread::spawn(move || {
  10              println!("table {table}: {}", copy[0]);
  11          }));
  12      }
  13      for waiter in waiters {
  14          waiter.join().unwrap();
  15      }
```

## 3. `rustviz-plugin/tests/p4_note_anchors.rs`

`pair.0@L8-9:line:partial_privilege`

> pair.0 is borrowed immutably by explicit and written. You can read pair.0 here but not change or move it.

The judge reported “L8-9: inferred keeps the borrow of pair.0 too, and isn't named; rustc: borrow later used by `&$left`”.

```rust
   2
   3  fn borrow_spelling() {
   4      let pair = (String::from("x"),);
   5      let _ = pair /* ref is trivia */ .0.len();
   6      let explicit = & /* punctuation is HIR */ pair.0;
   7      let (ref written,) = pair;
   8      let (inferred,) = &pair;
   9      assert_eq!(explicit, written);
  10      assert_eq!(written, inferred);
  11  }
  12
  13  fn guard_notes() {
  14      let cell = RefCell::new(0);
```

## 4. `rustviz-plugin/tests/learner/closures_compose.rs`

`second@b7_p1@L6:dot:borrow+parameter`

> second owns a value. call reborrows second immutably until it returns.

The judge reported “second moved out”.

```rust
   1  fn compose<A, B>(first: A, second: B) -> impl Fn(String) -> String
   2  where
   3      A: Fn(String) -> String,
   4      B: Fn(String) -> String,
   5  {
   6      move |text| second(first(text))
   7  }
   8
   9  fn main() {
  10      let suffix = String::from("!");
  11      let add_suffix = |text: String| text + &suffix;
  12      let upper = |text: String| text.to_uppercase();
```

## 5. `rustviz-plugin/tests/p4_owner_segments_review.rs`

`r@b19_p1>held@L96:arrow:static_die`

> r isn’t used on this branch, so the immutable borrow of held ends here.

The judge reported “rustc's loan of held is mutable, not immutable”.

```rust
  90  fn shared_restriction_without_a_runtime_referent(choose: bool) {
  91      let mut held = String::from("owner");
  92      let r = fixed_text(&held);
  93      if choose {
  94          println!("{r}");
  95      } else {
  96          held.push('!');
  97      }
  98  }
```

## 6. `rustviz-plugin/tests/inline/temporary_intervals_using_the_item_after_first_keeps_the_array_borrowe.rs`

`c>the_temporary_[String;_2]@b3_p0@L3:arrow:move`

> c moves to the temporary [String; 2].

The judge reported “c goes into array, nowhere: it is only borrowed, not to the temporary [String; 2]”.

```rust
   1  fn entries(a: String, b: String, c: String, d: String) {
   2      let _ = [a, b].len();
   3      let _ = [c, d].first().unwrap().len();
   4  }
   5  fn main() {}
```

## 7. `rustviz-plugin/tests/inline/drop_order_retained_field_then_inner_then_outer.rs`

`b@L3:dot:owner_go_out_of_scope`

> b goes out of scope. Its Box is dropped here.

The judge reported “a part of b moved out before: only the rest is dropped”.

```rust
   1  fn f(b: Box<Box<(String,String)>>) -> String {
   2      b.0
   3  }
```

## 8. `rustviz-plugin/tests/ref_end_on_other_path_1425.rs`

`x1>s1@L14:arrow:static_die`

> x1 isn’t used on this branch, so the immutable borrow of s1 ends here.

The judge reported “rustc's loan of s1 is mutable, not immutable”.

```rust
   8  // a conditional nested in it (#1428).
   9  fn mut_in_then_shared_in_else() {
  10      let mut s1 = String::from("x");
  11      let x1 = &s1[..];
  12      let c = true;
  13      if c {
  14          let m1 = &mut s1;
  15      } else {
  16          println!("{} {}", s1, x1);
  17      }
  18      let n1 = s1.len();
  19  }
  20
```

## 9. `rustviz-plugin/tests/pattern_fixes_1169_1181_1177.rs`

`u@L21:dot:move`

> u moves to the temporary (String, String).

The judge reported “u goes into , nowhere: it is only borrowed, not to the temporary (String, String)”.

```rust
  15      let p = Person { name: String::from("n"), bio: String::from("b") };
  16      _ = p.name;
  17      println!("{}", p.name);
  18      let t = String::from("t");
  19      let u = String::from("u");
  20      let a;
  21      (a, _) = (t, u);
  22      println!("{}", a);
  23  }
  24
  25  fn greet(Person { name, .. }: Person) {
  26      println!("{}", name);
  27  }
```

## 10. `rustviz-plugin/tests/assign_branch_struct_fields_1483.rs`

`b@b21_p3@L86:dot:borrow`

> k borrows b immutably. b stays borrowed until k is dropped on L97.

The judge reported “on L97 this borrow is over already”.

```rust
  80      }
  81  }
  82
  83  fn named(n: usize) {
  84      let a = String::from("a");
  85      let b = String::from("b");
  86      let mut k = N { p: &b };
  87      println!("{}", k.p);
  88      k = match n {
  89          0 => {
  90              let p = &a;
  91              N { p }
  92          }
```

## 11. `rustviz-plugin/tests/p4_owner_segments_review.rs`

`s>drop@L56:fn:move#2`

> When inner is false, s moves into drop.

The judge reported “s moves on only some of the ways over L56”.

```rust
  50      } else {
  51          inspect(&base);
  52      }
  53  }
  54
  55  fn sibling(outer: bool, inner: bool, s: String) {
  56      if outer { if inner { drop(s); } else { drop(s); }
  57          println!("moved");
  58      } else {
  59          println!("{s}");
  60      }
  61  }
  62
```

## 12. `rustviz-plugin/tests/edition2024/progen_1906_1127_44_event_on_dead_column.rs`

`v@L10:dot:return`

> The immutable borrow of v ends here.

The judge reported “on a way over L10 to L12 rustc still has this loan of v”.

```rust
   4
   5  fn main() {
   6      let mut s = String::from("hi");
   7      let o = Some(s);
   8      let mut v: Vec<String> = Vec::new();
   9      match v.as_slice() {
  10          [] => {
  11          }
  12          [x2] => {
  13          }
  14          [x21, rest @ ..] => {
  15              if let Some(x3) = v.first() && x21.is_empty() && let Some(y) = v.last() {
  16                  s = String::from("rust");
```

## 13. `rustviz-plugin/tests/inline/shadow_identity_a_later_let_in_a_guard_shadows_the_previous_link_first.rs`

`a@L5:dot:move+return`

> The value inside Some moves to x. The immutable borrow of the value inside Some ends here. The immutable borrow of the value inside Some ends here.

The judge reported “the value inside Some goes to x, not to x”.

```rust
   1  fn f(x: u32, a: Option<String>, b: Option<u8>, c: Option<i32>) {
   2      match a {
   3          Some(x) if let Some(x) = b
   4              && x > 0
   5              && let Some(x) = c => drop(x),
   6          _ => drop(x),
   7      }
   8  }
```

## 14. `rustviz-plugin/tests/ref_static_lender_mut.rs`

`r@L9:dot:acquire+test`

> This line reads what r points to. This line changes COUNTER through r.

The judge reported “what r points to is written on L9”.

```rust
   3  // the borrow-end arrow names the static.
   4  #![allow(static_mut_refs)]
   5  static mut COUNTER: i32 = 0;
   6
   7  fn main() {
   8      let r = unsafe { &mut COUNTER };
   9      *r += 1;
  10      println!("{}", r);
  11  }
```

## 15. `rustviz-plugin/tests/known_bugs/1626_repoint_return_let_else.rs`

`the_temporary_Args@L8:dot:owner_go_out_of_scope`

> The temporary Args goes out of scope. Its Args is dropped here.

The judge reported “the temporary Args's scope ends on L10, not on L8”.

```rust
   2  // Issue(s): #1626 (see known_bugs/README.md for what main draws wrong).
   3  fn main() {
   4      let mut a = String::from("a");
   5      let mut b = String::from("b");
   6      let mut r = &mut a;
   7      let Some(_) = std::env::args().nth(1) else {
   8          r = &mut b;
   9          return;
  10      };
  11      *r = String::new();
  12  }
  13
  14  // The last arm visited returns. Either of the other two can reach the write.
```

## 16. `rustviz-plugin/tests/inline/brief_conditions_earlier_mutable_pattern_does_not_undo_the_later_moves.rs`

`r@L9:dot:owner_go_out_of_scope`

> r goes out of scope. If it still has its value, that is dropped here.

The judge reported “r has no value on any way: nothing is dropped”.

```rust
   3          Ok(ref mut a) => {
   4              a.clear();
   5              r.unwrap()
   6          }
   7          Err(b) => b
   8      }
   9  }
```

## 17. `rustviz-plugin/tests/edition2024/chain_assigns_ref_no_else_603.rs`

`r@b4_p1>t@L10:arrow:static_die`

> The immutable borrow of t ends here.

The judge reported “on a way over L10 to L12 rustc still has this loan of t”.

```rust
   4
   5  fn skipped() {
   6      let s = String::from("hello");
   7      let t = String::from("hi");
   8      let y = Some(1);
   9      let mut r = &t;
  10      if let Some(_n) = y && { r = &s; r.len() > 3 } {
  11          println!("long");
  12      }
  13      println!("{}", r);
  14  }
  15
  16  fn unused_in_else() {
```

## 18. `rustviz-plugin/tests/edition2024/temporary_let_chain_partly_moved.rs`

`the_temporary_Result<String,_String>@b5_p1@L18:dot:owner_go_out_of_scope#2`

> When n &gt; 0 &amp;&amp; let Ok(u) = res() is true, the temporary Result&lt;String, String&gt; goes out of scope; if it still has its value, that is dropped here.

The judge reported “the temporary Result<String, String> has no value on any way: nothing is dropped”.

```rust
  12  }
  13
  14  fn main() {
  15      let n = 1;
  16      if n > 0 && let Ok(u) = res() {
  17          println!("{}", u);
  18      } else {
  19          println!("else");
  20      }
  21      if let (a, _) = pair() && a.len() > 3 {
  22          println!("{}", a);
  23      }
  24      let mut i = 0;
```

## 19. `rustviz-plugin/tests/shared_borrow_of_ref_var_925.rs`

`gx>s@L42:arrow:static_borrow`

> s borrows gx immutably.

The judge reported “s gets no borrow of gx by its type”.

```rust
  36  }
  37
  38  // `&gx` coerced to a `&String` is a reborrow through gx too.
  39  fn coerced_reborrow() {
  40      let c = String::from("c");
  41      let gx = &c;
  42      let s: &String = &gx;
  43      println!("{}", s);
  44  }
  45
  46  fn main() {
  47      borrow_shared_ref();
  48      borrow_mut_ref();
```

## 20. `rustviz-plugin/tests/edition2024/temporary_let_chain_scrutinee.rs`

`label>the_temporary_String@L19:arrow:move`

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from label to the_temporary_String”.

```rust
  13
  14  fn main() {
  15      let n = 1;
  16      if n > 0 && let Some(_) = make() {
  17          println!("then");
  18      }
  19      if label().len() > 0 && let Some(_) = make() && n > 1 {
  20          println!("then");
  21      } else {
  22          println!("else");
  23      }
  24      let mut i = 0;
  25      while i < 2 && let Some(_) = make() {
```

## 21. `rustviz-plugin/tests/shapes/str8_loop_repoint_bottom_read_top.rs`

`w>b@b6_p1@L29:arrow:mutable_die`

> After the last pass, w isn’t used after this, so the mutable borrow of b ends here.

The judge reported “no borrow of b is in force on L29: it ended before”.

```rust
  23      let mut w = &mut *r;
  24      for i in 0..2 {
  25          println!("{}", w);
  26          if i == 0 {
  27              r = &mut b;
  28              w = first(r);
  29          }
  30      }
  31  }
  32
  33  fn repoint_top_reborrow_bottom() {
  34      let mut a = String::from("a");
  35      let mut b = String::from("b");
```

## 22. `rustviz-plugin/tests/loop_break_call_arg.rs`

`re@L31:dot:borrow+return`

> When c is true, look reborrows what re points to immutably until it returns. When c is false, re isn’t used on this branch, so the immutable borrow of e ends here. re isn’t used after this, so the immutable borrow of e ends here.

The judge reported “the borrow of what re points to goes on behind L31”.

```rust
  25      let e = String::from("e");
  26      let f = String::from("f");
  27      let re = &e;
  28      let rf = &f;
  29      let c = e.len() > 0;
  30      look(loop {
  31          if c { break re; } else { break rf; }
  32      });
  33      let n = 2;
  34  }
  35
  36  fn one_break() {
  37      let mut g = String::from("g");
```

## 23. `rustviz-plugin/tests/p4_indexed_review.rs`

`a@b32_p4@L105:dot:borrow`

> shared borrows a immutably. a stays borrowed until shelf is dropped on L113.

The judge reported “shelf isn't used any more; shared keeps the borrow of a; rustc: borrow later used by `shared`”.

```rust
  99
 100  struct Shelf<'a, 'b> { items: Vec<&'a String>, guard: Watch<'b> }
 101
 102  fn sibling_drop() {
 103      let a = String::from("guarded");
 104      let b = String::from("temporary");
 105      let shared = &a;
 106      let mut shelf = Shelf { items: vec![shared], guard: Watch { r: shared } };
 107      keep(&mut shelf.items, &b);
 108      let r = shelf.items[0];
 109      black_box(());
 110      black_box(&b);
 111      black_box(r);
```

## 24. `rustviz-plugin/tests/inline/temporary_receipts_result_and_staging_on_one_row_have_one_producer.rs`

`value>the_temporary_String@L4:arrow:move`

> value moves to the temporary String.

The judge reported “value goes into consume, not to the temporary String”.

```rust
   1  fn load() -> Result<String, ()> { Ok(String::new()) }
   2  fn consume(_v: String, _other: String) {}
   3  fn run() -> Result<(), ()> {
   4      let value = String::from("fresh"); consume(value, load()?);
   5      Ok(())
   6  }
```

## 25. `rustviz-plugin/tests/box_partial_move_890.rs`

`bp@L40:dot:owner_go_out_of_scope`

> bp goes out of scope. Its Box is dropped here.

The judge reported “a part of bp moved out before: only the rest is dropped”.

```rust
  34      let (x, y) = *b4;
  35      println!("{} {}", x, y);
  36
  37      let bo = Box::new(O { pair: (String::from("e"), 4), k: 5 });
  38      let (s3, m) = (*bo).pair;
  39      println!("{} {} {}", s3, m, bo.k);
  40  }
```

## 26. `rustviz-plugin/tests/learner/methods_hit_current_player.rs`

`n@L13:dot:duplicate+owner_go_out_of_scope`

> n is copied into the new usize. n goes out of scope.

The judge reported “n's scope ends on L14, not on L13”.

```rust
   7      players: Vec<Player>,
   8      turn: usize,
   9  }
  10  impl Game {
  11      fn current(&mut self) -> &mut Player {
  12          let n = self.players.len();
  13          &mut self.players[self.turn % n]
  14      }
  15      fn hit(&mut self) -> Option<&String> {
  16          let player = self.current();
  17          player.lives = player.lives.checked_sub(1)?;
  18          self.turn += 1;
  19          self.players.iter().find(|p| p.lives == 0).map(|p| &p.name)
```

## 27. `rustviz-plugin/tests/reborrow_end_in_arm_then_fn_1532.rs`

`m2@L4:dot:return`

> When b is true, m2 isn’t used on this branch, so the mutable borrow of what m points to ends here.

The judge reported “no way with this condition comes here”.

```rust
   1  fn run(m: &mut String, b: bool) {
   2      let m2 = &mut *m;
   3      if b {
   4      } else {
   5          m2.push('a');
   6      }
   7  }
   8  fn main() {}
```

## 28. `rustviz-plugin/tests/ref_end_on_other_path_1425.rs`

`x4@L58:dot:return`

> x4 isn’t used on this branch, so the immutable borrow of s4 ends here.

The judge reported “on L58 the borrow of s4 is kept by m4, not by x4”.

```rust
  52
  53  fn shared_in_then_then_moved() {
  54      let s4 = String::from("x");
  55      let x4 = &s4;
  56      let c = true;
  57      if c {
  58          let m4 = &s4;
  59          println!("{}", m4);
  60      } else {
  61          println!("{}", x4);
  62      }
  63      let k4 = s4;
  64  }
```

## 29. `rustviz-plugin/tests/known_bugs/1588_field_repoint_in_arm.rs`

`h@b11_p3>s@b11_p3@L51:arrow:static_die`

> h isn’t used on this branch, so the immutable borrow of s ends here.

The judge reported “rustc has no loan of s on L51”.

```rust
  45  fn read_after_the_write(s: String, t: String, c: bool) {
  46      let mut h = Holder { r: &s };
  47      if c {
  48          h.r = &t;
  49          println!("{}", h.r);
  50      } else {
  51      }
  52  }
  53
  54  // The field copied from another reference in an `else if` chain's last
  55  // arm: its old loan of s and the new one of t end on that row, each
  56  // naming its own lender.
  57  fn copied_in_final_else(s: String, t: String, flag: bool) {
```

## 30. `rustviz-plugin/tests/struct_update_unbound.rs`

`p.name>the_temporary_P@b7_p0@L12:arrow:move`

> p.name moves to the temporary P.

The judge reported “p.name goes into , not to the temporary P”.

```rust
   6      tag: String,
   7      n: i32,
   8  }
   9
  10  fn main() {
  11      let p = P { name: String::from("a"), tag: String::from("t"), n: 0 };
  12      P { n: 1, ..p };
  13      let q = P { name: String::from("b"), tag: String::from("u"), n: 0 };
  14      let _ = P { name: String::from("c"), ..q };
  15      println!("{} {}", q.name, p.n);
  16  }
```

## 31. `rustviz-plugin/tests/borrow_end_nll.rs`

`m1>w@L72:arrow:mutable_die`

> m1 isn’t used after this, so the mutable borrow of w ends here.

The judge reported “on L72 the borrow of w is kept by m2, not by m1”.

```rust
  66      let mut u = String::from("u");
  67      let mut w = String::from("w");
  68      let mut m1 = &mut u;
  69      let mut m2 = &mut w;
  70      (m1, m2) = (m2, m1);
  71      m1.push('1');
  72      m2.push('2');
  73      u.push('!');
  74      w.push('!');
  75  }
  76
  77  fn main() {
  78      moved_struct();
```

## 32. `rustviz-plugin/tests/try_in_tuple_scrutinee_arm.rs`

`y>the_temporary_(Option<String>,_Option<String>)@b3_p0@L8:arrow:move`

> y moves to the temporary (Option&lt;String&gt;, Option&lt;String&gt;).

The judge reported “y goes into , nowhere: it is only borrowed, not to the temporary (Option<String>, Option<String>)”.

```rust
   2  // `if let … = (x, y)`) returns from the function on `Err`, and that drops
   3  // the temporary tuple too, with what of y's value is still in it (#653).
   4  // Only on that path: the tuple is otherwise dropped where the match or
   5  // the if branch ends.
   6
   7  fn in_arm(x: Option<String>, y: Option<String>, r: Result<i32, String>) -> Result<usize, String> {
   8      match (x, y) {
   9          (Some(a), _) => {
  10              let n = r?;
  11              Ok(a.len() + n as usize)
  12          }
  13          _ => Ok(0),
  14      }
```

## 33. `rustviz-plugin/tests/known_bugs/1699_try_projected_place.rs`

`maybe_nested@L55:dot:owner_go_out_of_scope`

> maybe_nested goes out of scope. Its Box is dropped here.

The judge reported “a part of maybe_nested moved out before: only the rest is dropped”.

```rust
  49  fn projected_in_branch(flag: bool, value: Result<String, String>) -> Result<(), String> {
  50      let maybe_nested = Box::new(Box::new(value));
  51      if flag {
  52          drop((**maybe_nested)?);
  53      }
  54      Ok(())
  55  }
  56
  57  fn projected_return(ret: &Option<Option<i32>>) -> Option<i32> {
  58      (*ret)?
  59  }
  60
  61  fn copied_poll(value: Poll<Result<i32, i32>>) -> Poll<Result<Poll<i32>, i32>> {
```

## 34. `rustviz-plugin/tests/learner/threads_scope_finds_winner.rs`

`tickets@b4_p0@L7:call:pass_by_static_reference`

> thread::scope borrows tickets immutably until it returns.

The judge reported “the borrow of tickets goes on behind L7”.

```rust
   1  use std::thread;
   2
   3  fn main() {
   4      let tickets = vec![14, 77, 20];
   5      let lucky = 77;
   6      let mut winner = None;
   7      thread::scope(|s| {
   8          s.spawn(|| {
   9              for (index, ticket) in tickets.iter().enumerate() {
  10                  if *ticket == lucky {
  11                      winner = Some(index);
  12                      break;
  13                  }
```

## 35. `rustviz-plugin/tests/known_bugs/1580_repoint_nested_arm_dead_loan.rs`

`r@b7_p4@L64:dot:return`

> r isn’t used on this branch, so the immutable borrow of s ends here.

The judge reported “rustc has no loan of s on L64”.

```rust
  58          if r.is_empty() {
  59          } else if b {
  60          } else {
  61              r = &t;
  62          }
  63      } else {
  64      }
  65  }
  66
  67  fn main() {}
```

## 36. `rustviz-plugin/tests/mut_ref_passed_as_shared_1329.rs`

`r@b15_p0@L21:dot:acquire+return+test`

> This line reads what r points to. This line changes e through r. r isn’t used after this, so the mutable borrow of e ends here.

The judge reported “what r points to is written on L21”.

```rust
  15
  16  // A call argument, then a write through r.
  17  fn call_arg() {
  18      let mut e = 0;
  19      let r = &mut e;
  20      look(r);
  21      *r += 1;
  22      println!("{}", e);
  23  }
  24
  25  // A `&mut` parameter.
  26  fn param(r: &mut i32) {
  27      look(r);
```

## 37. `rustviz-plugin/tests/break_field_out_1280.rs`

`returned>the_temporary_String@b21_p5@L97:arrow:move`

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from returned to the_temporary_String”.

```rust
  91      let _ = whole(true);
  92      let _ = tuple_field(true);
  93      let _ = nested(true);
  94      let _ = in_match(0);
  95      let _ = after_partial(true);
  96      let _ = pair(true);
  97      let _ = returned(true);
  98      let _ = boxed(true);
  99  }
```

## 38. `rustviz-plugin/tests/struct_parts_follow_moves_1154_1168.rs`

`q3>the_temporary_(Q,_i32)@L21:arrow:move`

> q3 moves to the temporary (Q, i32).

The judge reported “q3 goes into , not to the temporary (Q, i32)”.

```rust
  15      println!("{}", a);
  16  }
  17
  18  // Nothing binds the tuple at all.
  19  fn let_wild() {
  20      let q3 = Q { s: String::from("y") };
  21      let _ = (q3, 5);
  22  }
  23
  24  // A `ref` binding extends the temporary to the end of the block.
  25  fn let_ref() {
  26      let q4 = mk();
  27      let (n4, ref r4) = (1, q4);
```

## 39. `rustviz-plugin/tests/ext_temp_in_some_or_array_1357.rs`

`String::from>the_temporary_String@b5_p1@L19:arrow:move`

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from String::from to the_temporary_String”.

```rust
  13      let u = Some(&make_user().name);
  14      let a = [&make_user().name];
  15      println!("{:?} {:?} {:?} {:?}", o, t, u, a);
  16  }
  17  fn mixed() {
  18      let s = String::from("a");
  19      let a = [&String::from("x"), &s];
  20      println!("{:?}", a);
  21  }
  22  fn nested() {
  23      let o = Some(Some(&String::from("x")));
  24      let a = [Some(&make_user().name)];
  25      println!("{:?} {:?}", o, a);
```

## 40. `rustviz-plugin/tests/ref_reassigned_other_ref_dead_1439.rs`

`s5@L67:dot:return`

> The immutable borrow of s5 ends here.

The judge reported “behind L67 the borrow of s5 is still in force: x5 keeps it; rustc: borrow later used by `x5`”.

```rust
  61  fn other_ref_used_after(c: bool) {
  62      let s5 = String::from("x");
  63      let t5 = String::from("y");
  64      let mut r5 = &s5;
  65      let x5 = &s5;
  66      if c {
  67          r5 = &t5;
  68      } else {
  69          println!("{}", r5);
  70      }
  71      println!("{}", x5);
  72  }
  73
```

## 41. `rustviz-plugin/tests/learner/closures_compose.rs`

`first@b7_p1@L6:dot:borrow+parameter`

> first owns a value. call reborrows first immutably until it returns.

The judge reported “first moved out”.

```rust
   1  fn compose<A, B>(first: A, second: B) -> impl Fn(String) -> String
   2  where
   3      A: Fn(String) -> String,
   4      B: Fn(String) -> String,
   5  {
   6      move |text| second(first(text))
   7  }
   8
   9  fn main() {
  10      let suffix = String::from("!");
  11      let add_suffix = |text: String| text + &suffix;
  12      let upper = |text: String| text.to_uppercase();
```

## 42. `rustviz-plugin/tests/assign_branch_reborrow_holder_1482.rs`

`vec!>w@b5_p0@L59:fn:move`

> w gets a Vec.

The judge reported “w gets no value on L59”.

```rust
  53      let mut b = String::from("b");
  54      let mut w = vec![&mut b];
  55      w[0].push('!');
  56      w = match n {
  57          0 => {
  58              let q = &mut a;
  59              vec![q]
  60          }
  61          _ => vec![&mut b],
  62      };
  63      w[0].push('?');
  64      println!("{} {}", a, b);
  65  }
```

## 43. `rustviz-plugin/tests/let_else_temp_fork_1481.rs`

`the_temporary_Option<(String,_String)>@b14_p4@L58:dot:owner_go_out_of_scope`

> The temporary Option&lt;(String, String)&gt; goes out of scope. Its Option&lt;(String, String)&gt; is dropped here.

The judge reported “the temporary Option<(String, String)>'s scope ends on L61, not on L58”.

```rust
  52  }
  53
  54  // A `ref` binding borrows from the temporary.
  55  fn ref_binding() {
  56      let s = String::from("s");
  57      let Some((ref b, _)) = opt_pair() else {
  58          return;
  59      };
  60      println!("{} {}", s, b);
  61  }
  62
  63  fn main() {}
```

## 44. `rustviz-plugin/tests/scrutinee_temp_wording_794.rs`

`f>x@b6_p0@L31:arrow:move`

> f moves to x.

The judge reported “nothing is done with f on L31”.

```rust
  25          println!("some");
  26      }
  27  }
  28
  29  fn bind_drop(f: String) {
  30      match Some(f) {
  31          Some(x) => drop(x),
  32          None => {}
  33      }
  34  }
  35
  36  fn bind_print(g: String) {
  37      match Some(g) {
```

## 45. `rustviz-plugin/tests/shapes/cr_o18_loop_later.rs`

`b@L9:dot:borrow+return`

> When i == 0 is true, r borrows b immutably; the immutable borrow of b ends here. After the last pass, r isn’t used after this, so the immutable borrow of b ends here.

The judge reported “no borrow of b is in force on L9: it ended before”.

```rust
   3  fn main() {
   4      let a = String::from("a");
   5      let b = String::from("b");
   6      let mut r = &a;
   7      for i in 0..2 {
   8          println!("{}", r);
   9          if i == 0 { r = &b; }
  10      }
  11  }
```

## 46. `rustviz-plugin/tests/exit_maybe_init_1436.rs`

`String::from>the_temporary_String@b13_p0@L108:arrow:move`

> When c is true, the temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from String::from to the_temporary_String”.

```rust
 102      }
 103      println!("{}", s);
 104  }
 105
 106  fn temp_try(c: bool) -> Result<(), ()> {
 107      let s = String::from("s");
 108      let r = if c { &String::from("x") } else { &s };
 109      println!("{}", r);
 110      let _t = bar()?;
 111      Ok(())
 112  }
 113
 114  fn temp_break(v: Vec<i32>) {
```

## 47. `rustviz-plugin/tests/box_partial_move_890.rs`

`bq@L40:dot:owner_go_out_of_scope`

> bq goes out of scope. Its Box is dropped here.

The judge reported “a part of bq moved out before: only the rest is dropped”.

```rust
  34      let (x, y) = *b4;
  35      println!("{} {}", x, y);
  36
  37      let bo = Box::new(O { pair: (String::from("e"), 4), k: 5 });
  38      let (s3, m) = (*bo).pair;
  39      println!("{} {} {}", s3, m, bo.k);
  40  }
```

## 48. `rustviz-plugin/tests/inline/geometry_routes_guard_rail_borrowed_match.rs`

`item@L6:dot:owner_go_out_of_scope+return`

> The immutable borrow of item ends here. item goes out of scope. Its Option is dropped here.

The judge reported “item's scope ends on L12, not on L6”.

```rust
   1  // combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
   2  fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
   3      let mut out = Vec::new();
   4      for item in items {
   5          let s = match &item {
   6              Some(s) if s.len() > 5 => continue,
   7              Some(s) if s.len() < 4 => s.clone(),
   8              Some(_) => continue,
   9              None => continue,
  10          };
  11          out.push(s);
  12      }
```

## 49. `rustviz-plugin/tests/rv3_temporary_review.rs`

`caller>f@b31_p0@L58:arrow:init_ref_param`

> The caller passes a function pointer as f.

The judge reported “f is a `fn() -> !`, not a function pointer”.

```rust
  52      fn drop(&mut self) { panic!("boom"); }
  53  }
  54  fn diverges() -> ! {
  55      { let _bomb = Bomb; }
  56      loop {}
  57  }
  58  fn indirect(f: fn() -> !) {
  59      let live = &make();
  60      println!("{live}");
  61      f();
  62  }
  63  fn implicit() {
  64      let live = &make();
```

## 50. `rustviz-plugin/tests/assign_branch_struct_fields_1483.rs`

`a@b9_p0@L25:dot:borrow`

> r borrows a immutably. a stays borrowed until h is dropped on L37.

The judge reported “on a path here a's borrow is held by r, not by h; rustc: borrow later used by `r`”.

```rust
  19      let a = String::from("a");
  20      let b = String::from("b");
  21      let c = a.len() > 0;
  22      let mut h = H(&b);
  23      println!("{}", h.0);
  24      h = if c {
  25          let r = &a;
  26          H(r)
  27      } else {
  28          let r = &b;
  29          H(r)
  30      };
  31      println!("{}", h.0);
```

## 51. `rustviz-plugin/tests/manually_drop_maybe_moved_1147.rs`

`u@L89:dot:owner_go_out_of_scope`

> u goes out of scope. Its S is dropped here.

The judge reported “a part of u moved out before: only the rest is dropped”.

```rust
  83
  84  fn md_field_maybe_moved(c: bool) {
  85      let u = S { a: String::from("a"), n: NoDrop(1), m: ManuallyDrop::new(String::from("m")) };
  86      if c {
  87          take(u.m);
  88      }
  89  }
  90
  91  fn plain_field_maybe_moved(c: bool) {
  92      let v = S { a: String::from("a"), n: NoDrop(1), m: ManuallyDrop::new(String::from("m")) };
  93      if c {
  94          take_n(v.n);
  95      }
```

## 52. `rustviz-plugin/tests/inline/tooltip_receiver_interval_split_question.rs`

`val@L3:dot:acquire+move+return`

> When ? succeeds, val gets a mutable reference; val moves into push; val isn’t used after this, so the mutable borrow of o ends here.

The judge reported “the program has no variable `val`: the compiler made it”.

```rust
   1  fn write(mut o: Option<String>, flag: bool) -> Option<String> {
   2      if flag {
   3          o.as_mut()?.push('!');
   4      }
   5      o
   6  }
```

## 53. `rustviz-plugin/tests/edition2024/opaque_fork_end_1884.rs`

`caller>route@L7:arrow:init_ref_param`

> The caller passes a function pointer as route.

The judge reported “route is a `for<> fn((&mut std::string::String, &mut std::string::String)) -> &mut std::string::String`, not a function pointer”.

```rust
   1  type Route = for<'a> fn((&'a mut String, &'a mut String)) -> &'a mut String;
   2
   3  fn first<'a>((a, _): (&'a mut String, &'a mut String)) -> &'a mut String { a }
   4  fn second<'a>((_, b): (&'a mut String, &'a mut String)) -> &'a mut String { b }
   5  fn take(w: &mut String) { w.push('!'); }
   6
   7  fn with_else(o: Option<i32>, route: Route) -> (String, String) {
   8      let mut v = String::from("v");
   9      let mut t = String::from("t");
  10      let r = &mut v;
  11      if let Some(x) = o && {
  12          let inputs = (r, &mut t);
  13          let wr = route(
```

## 54. `rustviz-plugin/tests/or_pattern_while_let_different_places.rs`

`u.1@L3-4:line:full_privilege_uninit`

> u.1 may have no value yet.

The judge reported “L3-4: on the ways a program can take u.1 has its value”.

```rust
   1  fn main() {
   2      let u = (String::from("c"), String::from("d"));
   3      while let (x, _) | (_, x) = u {
   4          println!("{}", x);
   5          break;
   6      }
   7  }
```

## 55. `rustviz-plugin/tests/learner/refcell_match_on_borrow.rs`

`queue@L5:dot:borrow`

> borrow borrows queue immutably. queue stays borrowed until n is dropped on L8.

The judge reported “n has no borrow of queue on L5”.

```rust
   1  use std::cell::RefCell;
   2
   3  fn main() {
   4      let queue = RefCell::new(vec![1, 2, 3]);
   5      match queue.borrow().first() {
   6          Some(n) => println!("first {}", n),
   7          None => println!("empty"),
   8      }
   9      queue.borrow_mut().push(4);
  10      let last = queue.borrow_mut().pop();
  11      if let Some(n) = last {
```

## 56. `rustviz-plugin/tests/learner/closures_compose.rs`

`second@b3_p0>caller@L6:arrow:move`

> second moves into the closure.

The judge reported “it doesn't name caller: nothing in it goes from second to caller”.

```rust
   1  fn compose<A, B>(first: A, second: B) -> impl Fn(String) -> String
   2  where
   3      A: Fn(String) -> String,
   4      B: Fn(String) -> String,
   5  {
   6      move |text| second(first(text))
   7  }
   8
   9  fn main() {
  10      let suffix = String::from("!");
  11      let add_suffix = |text: String| text + &suffix;
  12      let upper = |text: String| text.to_uppercase();
```

## 57. `rustviz-plugin/tests/rv3_temporary_review.rs`

`x@b11_p0>the_temporary_String@b11_p0@L21:arrow:mutable_die`

> x isn’t used after this, so the mutable borrow of the temporary String ends here.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from x to the_temporary_String”.

```rust
  15      }
  16  }
  17
  18  fn mutable_temp() {
  19      let x = &mut make();
  20      x.push('!');
  21      println!("{x}");
  22  }
  23
  24  enum Payload { One(String), Two(String, String), Other }
  25  fn payload(two: bool) -> Payload {
  26      if two { Payload::Two(make(), make()) } else { Payload::One(make()) }
  27  }
```

## 58. `rustviz-plugin/tests/let_temp_dropped_at_panic.rs`

`r>the_temporary_String@L7:arrow:static_die`

> When x == 0 is true, r isn’t used on this branch, so the immutable borrow of the temporary String ends here.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from r to the_temporary_String”.

```rust
   1  // #553 with a panic (#410): a `let`-extended temporary (#400) still
   2  // alive at a panic is dropped as the panic unwinds. Every path out of
   3  // `g` panics or returns, so no drop dot of the temporary may say "at
   4  // the end of the block".
   5  fn g(x: u32) -> usize {
   6      let r = &String::from("b");
   7      if x == 0 {
   8          panic!("zero");
   9      } else {
  10          return r.len();
  11      }
  12  }
  13
```

## 59. `rustviz-plugin/tests/rv3_issues/1711_struct_array_elem_and_box_content_moved.rs`

`p.q@L7:dot:owner_go_out_of_scope`

> Its Box is dropped here.

The judge reported “a part of p.q moved out before: only the rest is dropped”.

```rust
   1  struct P { a: [String; 2], q: Box<String>, z: String }
   2
   3  fn run(p: P) {
   4      let [x, _] = p.a;
   5      drop(*p.q);
   6      let n = 1;
   7  }
```

## 60. `rustviz-plugin/tests/scrutinee_literal_temps_954.rs`

`the_temporary_Q@b11_p1.name>the_temporary_(Option<String>,_String)@b11_p1@L33:arrow:move`

> field name of the temporary Q moves to the temporary (Option&lt;String&gt;, String).

The judge reported “field name of the temporary Q goes into , nowhere: it is only borrowed, not to the temporary (Option<String>, String)”.

```rust
  27      if let (Some(c), _) = (y, make_q().name) {
  28          println!("{}", c);
  29      } else {
  30          println!("none");
  31      }
  32      let w = Some(String::from("w"));
  33      match (w, make_q().name) {
  34          (Some(e), _) => println!("{}", e),
  35          _ => println!("none"),
  36      }
  37      let v = Some(String::from("v"));
  38      let (Some(a), _) = (v, make()) else {
  39          return;
```

## 61. `rustviz-plugin/tests/or_pattern_tuple_scrutinee_nested.rs`

`the_temporary_(String,_(String,_String))@b6_p3.1.1@L30-31:line:full_privilege_uninit`

> field 1 of field 1 of the temporary (String, (String, String)) may have no value yet.

The judge reported “L30-31: on the ways a program can take field 1 of field 1 of the temporary (String, (String, String)) has its value”.

```rust
  24  }
  25
  26  fn if_let() {
  27      let s3 = String::from("s3");
  28      let w = (String::from("w0"), String::from("w1"));
  29      if let (o, (n, _) | (_, n)) = (s3, w) {
  30          println!("{} {}", o, n);
  31      }
  32  }
  33
  34  fn main() {
  35      tuple_var();
  36      nested_literal();
```

## 62. `rustviz-plugin/tests/inline/opposed_choices_an_untaken_move_and_its_receipt_still_describe_their_o.rs`

`x@L3:dot:move`

> When b is true, x moves into the new Option.

The judge reported “nothing is done with x on L3; it is true the other way round”.

```rust
   1  fn run(a: bool, b: bool, x: String, y: String) {
   2      let z = 'out: {
   3          if !b { break 'out Some(if b { x } else { y }); }
   4          None
   5      };
   6      drop(z);
   7  }
```

## 63. `rustviz-plugin/tests/inline/opt_middle_name.rs`

`full_name>the_temporary_String@b9_p0@L26:arrow:move`

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from full_name to the_temporary_String”.

```rust
  20  fn main() {
  21      let mut person = Person {
  22          first: String::from("Mary"),
  23          middle: None,
  24          last: String::from("Shelley"),
  25      };
  26      println!("{}", person.full_name());
  27
  28      person.middle = Some(String::from("Wollstonecraft"));
  29      println!("{}", person.full_name());
  30  }
```

## 64. `rustviz-plugin/tests/inline/leaving_arms_value_skips_a_match_arm_that_returns.rs`

`engine@L9:dot:acquire`

> engine gets a String.

The judge reported “engine gets no value on L9”.

```rust
   3      match kind {
   4          1 => engine = String::from("diesel"),
   5          _ => {
   6              println!("unknown");
   7              return;
   8          }
   9      }
  10      println!("{engine}");
  11  }
  12  fn main() { pick(1); }
```

## 65. `rustviz-plugin/tests/inline/drop_glyphs_two_fields_of_a_tuple_remain.rs`

`b@L6:dot:move`

> b moves to the temporary [String; 3].

The judge reported “b goes into array, nowhere: it is only borrowed, not to the temporary [String; 3]”.

```rust
   1  fn make() -> String { "fresh".to_owned() }
   2  fn main() {
   3      let a = make();
   4      let b = make();
   5      let c = make();
   6      let n = [a, b, c].len();
   7      let x = make();
   8      let y = make();
   9      let z = make();
  10      let s = (y, x, z).1;
  11      println!("{s} {n}");
  12  }
```

## 66. `rustviz-plugin/tests/known_bugs/1694_nested_overlapping_loans.rs`

`v17@L20:dot:borrow+return`

> deref borrows v17 immutably. The immutable borrow of v17 ends here.

The judge reported “behind L20 the borrow of v17 is still in force: other17 keeps it; rustc: borrow later used by `other17`”.

```rust
  14      }
  15      other.unwrap();
  16  }
  17
  18  fn direct(v17: Vec<String>, c: bool, s17: String) {
  19      let other17 = &v17[0];
  20      if let Some(x17) = v17.first() {
  21          if c {
  22              drop(s17);
  23              x17.clone();
  24          }
  25      }
  26      other17.len();
```

## 67. `ref/read-programs/c1__iter_zip_scores.rs`

`bonus@b4_p1@L11:dot:acquire+test`

> This line reads bonus. This line changes bonus.

The judge reported “bonus is lent mutably on L11”.

```rust
   5      let table: Vec<(String, i32)> = names.into_iter().zip(points).collect();
   6      let mut bonus = 0;
   7
   8      let with_bonus: Vec<String> = table
   9          .iter()
  10          .map(|(name, score)| {
  11              bonus += 1;
  12              format!("{}: {}", name, score + bonus)
  13          })
  14          .collect();
  15
  16      println!("{}", with_bonus.join("\n"));
  17      let total: i32 = table.iter().map(|(_, score)| score).sum();
```

## 68. `ref/read-programs/e3__labels_break_value.rs`

`product@b4_p1@L24:dot:owner_go_out_of_scope`

> product goes out of scope.

The judge reported “product's scope ends on L25, not on L24”.

```rust
  18
  19  fn main() {
  20      for product in [35, 97] {
  21          match find_factors(product) {
  22              Some((a, b)) => println!("{} = {} * {}", product, a, b),
  23              None => println!("{} is not in the table", product),
  24          }
  25      }
  26  }
```

## 69. `rustviz-plugin/tests/literal_holds_refs_1433.rs`

`e@L23:dot:borrow`

> The loop borrows e immutably. e stays borrowed until x is dropped on L23.

The judge reported “behind L23 the borrow is still in force: a hidden value, x keeps it”.

```rust
  17      for r in vec![&g] {
  18          println!("{}", r);
  19      }
  20      for m in [&mut f] {
  21          m.push('!');
  22      }
  23      for (x, y) in [(&e, &g)] {
  24          println!("{} {}", x, y);
  25      }
  26  }
```

## 70. `rustviz-plugin/tests/vfix14a2_nc5_break_if_value.rs`

`a@L10:dot:move+owner_go_out_of_scope`

> When d is true, a moves to n. When c is true, a goes out of scope; if it still has its value, that is dropped here.

The judge reported “a moves on only some of the ways over L10”.

```rust
   4  struct D(&'static str);
   5  impl Drop for D { fn drop(&mut self) { println!("  drop {}", self.0); } }
   6  fn g(c: bool, d: bool) -> &'static str {
   7      let n = 'outer: loop {
   8          let a = D("a");
   9          let b = D("b");
  10          if c { break 'outer if d { a } else { b }; }
  11      };
  12      println!("  n holds {}", n.0);
  13      n.0
  14  }
  15  fn main() { println!("d=true:"); g(true, true); println!("d=false:"); g(true, false); }
```

## 71. `rustviz-plugin/tests/non_ascii_names_1160.rs`

`String::from>名前@L12:arrow:move`

> 名前 gets a String.

The judge reported “it doesn't name 名前: nothing in it goes from String::from to 名前”.

```rust
   6  fn länge(s: String) -> usize { s.len() }
   7  fn main() {
   8      let café = String::from("naïve"); let t = café;
   9      let p = Punkt { größe: 3 };
  10      println!("é → {} {}", t, p.größe); // emoji 🦀 in a comment
  11      let n = länge(t);
  12      let 名前 = String::from("日本語 🦀"); let r = &名前;
  13      println!("{} {}", n, r);
  14      let f = Farbe::Grün(1);
  15      if let Farbe::Grün(x) = f { println!("{}", x); }
  16      let _b = Farbe::Blau;
  17  }
```

## 72. `rustviz-plugin/tests/geometry_1907/rv3_1907_1127_05_line_through_fork.rs`

`s3@L8-9:line:partial_privilege`

> s3 holds a unit value.

The judge reported “L8-9: s3 is a `()`, not a unit value”.

```rust
   2      let s = String::from("hi");
   3      let o = Some(s.clone());
   4      let x2 = &s[..];
   5      if x2.len() > 1 && let Some(x3) = &o && x3.len() > 1 {
   6      } else {
   7          let s3 = 'blk: {
   8              if s.len() > 1 { }
   9          };
  10      }
  11      let s4;
  12      s4 = s;
  13  }
```

## 73. `rustviz-plugin/tests/let_pattern_literal_unbound_moves.rs`

`u@L22:dot:move`

> u moves to the temporary [String; 3].

The judge reported “u goes into array, nowhere: it is only borrowed, not to the temporary [String; 3]”.

```rust
  16      let (x, _) = (m, n);
  17      let q = String::from("q");
  18      let r = String::from("r");
  19      let P { ref name, .. } = P { name: q, age: r };
  20      let u = String::from("u");
  21      let w = String::from("w");
  22      let [ref k, _, ..] = [u, w, String::new()];
  23      let z = String::from("z");
  24      let _ = z;
  25      println!("{} {} {} {} {} {} {}", a, e, i, x, name, k, z);
  26  }
```

## 74. `rustviz-plugin/tests/learner/slices_double_ends.rs`

`only@L6:dot:acquire+return+test`

> This line reads what only points to. This line changes an element of what values points to through only. only isn’t used after this, so the mutable borrow of an element of what values points to ends here.

The judge reported “what only points to is written on L6”.

```rust
   1  fn double_ends(values: &mut [i32]) {
   2      if let [first, .., last] = values {
   3          *first *= 2;
   4          *last *= 2;
   5      } else if let [only] = values {
   6          *only *= 4;
   7      }
   8  }
   9
  10  fn main() {
  11      let mut scores = [3, 5, 7];
  12      double_ends(&mut scores);
```

## 75. `rustviz-plugin/tests/p4_owner_segments_review.rs`

`l>left@L72:arrow:mutable_die`

> l isn’t used on this branch, so the mutable borrow of left ends here.

The judge reported “no borrow of left is in force on L72: it ended before”.

```rust
  66  }
  67
  68  fn same_row_successor(mut left: String, mut right: String, take_left: bool) {
  69      let l = &mut left;
  70      let r = &mut right;
  71      if take_left { l.push('!'); } else {
  72          r.push('!');
  73      }
  74  }
  75
  76  fn partial_move_edge(pair: Pair, take_field: bool, choose: bool) {
  77      let shared = &pair.b;
  78      if take_field {
```

## 76. `rustviz-plugin/tests/known_bugs/1796_dead_loan_maybe_repoint.rs`

`x@L6:dot:borrow+return`

> push borrows x mutably until it returns. The immutable borrow of x ends here.

The judge reported “rustc's loan of x is mutable, not immutable”.

```rust
   1  // Known bug, from the closed 2.x fix PRs (cx/cx-text-b); kept as a RustViz 3 regression case.
   2  // Issue(s): #1796 (see known_bugs/README.md for what main draws wrong).
   3  fn push(mut x: String, y: String, c: bool, d: bool) {
   4      let mut r = &x;
   5      if c {
   6          x.push('x');
   7          if d {
   8              r = &y;
   9              println!("{}", r);
  10          }
  11      } else {
  12          println!("{}", r);
```

## 77. `rustviz-plugin/tests/rv3_issues/1809_nested_box_move_out.rs`

`boxed@L5:dot:owner_go_out_of_scope`

> boxed goes out of scope. Its Box is dropped here.

The judge reported “a part of boxed moved out before: only the rest is dropped”.

```rust
   1  fn main() {
   2      let boxed = Box::new(Box::new(String::from("hello")));
   3      let text = **boxed;
   4      drop(text);
   5  }
```

## 78. `rustviz-plugin/tests/one_line_diamond_1306_1308_1309.rs`

`e@L48:dot:acquire+drop`

> When d is false, e gets a String; the old value of e is dropped here.

The judge reported “e gets it on only some of the ways over L48”.

```rust
  42  }
  43  fn match_in_else(c: bool, n: u8, f: String, g: String, h: String) {
  44      if c { take(f) } else { match n { 0 => take(g), _ => take(h) } }
  45  }
  46  fn chain_apart(c: bool, d: bool, f: String, mut a: String, g: String, mut b: String, h: String, mut e: String) {
  47      println!("{} {} {}", a, b, e);
  48      if c { a = f } else if d { b = g } else { e = h }
  49      println!("{} {} {}", a, b, e);
  50  }
  51  fn in_loop(v: Vec<(String, String, String)>, c: bool, d: bool) {
  52      for (f, g, h) in v {
  53          if c { take(f) } else if d { take(g) } else { take(h) }
  54      }
```

## 79. `rustviz-plugin/tests/edition2024/opaque_fork_end_1884.rs`

`route@L16-17:line:partial_privilege`

> route holds a function pointer.

The judge reported “L16-17: route is a `for<> fn((&mut std::string::String, &mut std::string::String)) -> &mut std::string::String`, not a function pointer”.

```rust
  10      let r = &mut v;
  11      if let Some(x) = o && {
  12          let inputs = (r, &mut t);
  13          let wr = route(
  14              inputs,
  15          );
  16          take(wr);
  17          true
  18      } && x > 5 {
  19          v.push('Y');
  20      } else {
  21          v.push('N');
  22      }
```

## 80. `rustviz-plugin/tests/inline/ref_last_line.rs`

`last@L3-4:line:full_privilege`

> last holds an Option that borrows what text points to and what line points to.

The judge reported “L3-4: last borrows what line points to on no path here”.

```rust
   1  fn last_line(text: &str) -> Option<&str> {
   2      let mut last = None;
   3      for line in text.lines() {
   4          let trimmed = line.trim();
   5          if trimmed.is_empty() {
   6              continue;
   7          }
   8          last = Some(trimmed);
   9      }
```

## 81. `rustviz-plugin/tests/or_pattern_let_struct_different_places.rs`

`t.1@L5-6:line:full_privilege_uninit`

> t.1 may have no value yet.

The judge reported “L5-6: on the ways a program can take t.1 has its value”.

```rust
   1  struct P { n: String }
   2  fn main() {
   3      let t = (P { n: String::from("a") }, P { n: String::from("b") });
   4      let ((x, _) | (_, x)) = t;
   5      println!("{}", x.n);
   6  }
```

## 82. `rustviz-plugin/tests/learner/closures_counter_returned_twice.rs`

`count@b3_p0>caller@L3:arrow:copy`

> count is copied into the closure.

The judge reported “it doesn't name caller: nothing in it goes from count to caller”.

```rust
   1  fn make_counter(step: u32) -> impl FnMut() -> u32 {
   2      let mut count = 0;
   3      move || {
   4          count += step;
   5          count
   6      }
   7  }
   8
   9  fn main() {
```

## 83. `rustviz-plugin/tests/rv3_issues/1787_box_emptied_return_if.rs`

`b@L8:dot:owner_go_out_of_scope`

> b goes out of scope. Its Box is dropped here.

The judge reported “a part of b moved out before: only the rest is dropped”.

```rust
   2      let mut b = Box::new(String::from("a"));
   3      let _old = *b;
   4      if early {
   5          return if c { b = Box::new(String::new()); b } else { q };
   6      }
   7      q
   8  }
```

## 84. `rustviz-plugin/tests/edition2024/dead_else_review_1873.rs`

`saved@b17_p0@L94-95:line:full_privilege_uninit`

> saved may have no value yet.

The judge reported “L94-95: on the ways a program can take saved has its value”.

```rust
  88      let saved: String;
  89      if let binding = m {
  90          saved = binding;
  91      } else if c {
  92          drop(b);
  93      }
  94      println!("after");
  95  }
  96
  97  fn before_return(input: String) {
  98      let saved: String;
  99      if let binding = input {
 100          saved = binding;
```

## 85. `rustviz-plugin/tests/ref_end_on_other_path_1425.rs`

`x5>s5@L70:arrow:static_die`

> x5 isn’t used after this, so the immutable borrow of s5 ends here.

The judge reported “on a way over L70 to L74 rustc still has this loan of s5”.

```rust
  64  }
  65
  66  fn mut_in_if_let_then_moved() {
  67      let mut s5 = String::from("x");
  68      let x5 = &s5;
  69      let o = Some(2);
  70      if let Some(_v) = o {
  71          let m5 = &mut s5;
  72          m5.push('b');
  73      } else {
  74          println!("{}", x5);
  75      }
  76      let k5 = s5;
```

## 86. `rustviz-plugin/tests/ctor_literals_768.rs`

`s@L29-30:line:partial_privilege`

> s is borrowed immutably by b. Until L43, you can read s but not change or move it.

The judge reported “L29-30: this borrow of s ends on L41, not on L43”.

```rust
  23      }
  24      match Some(7) {
  25          Some(y) => println!("{}", y),
  26          None => {}
  27      }
  28      let s = String::from("hi");
  29      let b = Some(&s);
  30      let w = W { a: &s, n: 2 };
  31      let c = Some(w);
  32      let d = Some(W { a: &s, n: 3 });
  33      take(Some(&s));
  34      let m = String::from("m");
  35      let moved = Some(m);
```

## 87. `rustviz-plugin/tests/inline/geometry_routes_match_position_jump_around_loop.rs`

`node@L13:dot:owner_go_out_of_scope`

> node goes out of scope. Its Box is dropped here.

The judge reported “a part of node moved out before: only the rest is dropped”.

```rust
   7  fn find_prefix(mut cur: Option<Box<Node>>, prefix: &str) -> Option<String> {
   8      'walk: loop {
   9          let Some(node) = cur else {
  10              break 'walk None;
  11          };
  12          if node.val.starts_with(prefix) {
  13              break 'walk Some(node.val);
  14          }
  15          cur = node.next;
  16      }
  17  }
  18
  19  fn main() {
```

## 88. `rustviz-plugin/tests/p4_owner_segments_review.rs`

`s>drop@L56:fn:move`

> When inner is true, s moves into drop.

The judge reported “s moves on only some of the ways over L56”.

```rust
  50      } else {
  51          inspect(&base);
  52      }
  53  }
  54
  55  fn sibling(outer: bool, inner: bool, s: String) {
  56      if outer { if inner { drop(s); } else { drop(s); }
  57          println!("moved");
  58      } else {
  59          println!("{s}");
  60      }
  61  }
  62
```

## 89. `rustviz-plugin/tests/one_line_nested_if_return_1534.rs`

`s2@b6_p3>drop@L22:arrow:move`

> When s2.is_empty() is true, s2 moves into drop.

The judge reported “s2 moves on only some of the ways over L22”.

```rust
  16  fn empty_else(c: bool) {
  17      let s2 = String::from("hi");
  18      if c { if s2.is_empty() { return; } } else { }
  19  }
  20  fn moved_in_inner(c: bool) {
  21      let s2 = String::from("hi");
  22      if c { if s2.is_empty() { drop(s2); } } else { s2.len(); }
  23  }
  24  fn match_arm(n: u8) {
  25      let s2 = String::from("hi");
  26      match n { 0 => if s2.is_empty() { return; }, _ => { s2.len(); } }
  27  }
  28  fn if_let(o: Option<i32>) {
```

## 90. `rustviz-plugin/tests/boxed_closure_borrow_1104.rs`

`v@L53:dot:borrow`

> r borrows v immutably. v stays borrowed until m is dropped on L57.

The judge reported “m isn't used any more; r keeps the borrow of v”.

```rust
  47      println!("{}", u);
  48      a
  49  }
  50
  51  fn through_ref() -> bool {
  52      let v = String::from("d");
  53      let r = &v;
  54      let m = boxed(|x| r.len() == *x as usize);
  55      let hit = m(&1);
  56      hit
  57  }
  58
  59  fn main() {
```

## 91. `rustviz-plugin/tests/inline/geometry_routes_staged_exit_plain.rs`

`x>v@L3:arrow:move`

> When left is true, x moves to v.

The judge reported “x moves on only some of the ways over L3”.

```rust
   1  fn run(choose: bool, left: bool, x: String, y: String) {
   2      let v = loop {
   3          if choose { break if left { x } else { y }; }
   4          return;
   5      };
   6      drop(v);
   7  }
```

## 92. `rustviz-plugin/tests/known_bugs/1653_or_pattern_unreachable.rs`

`else_pair.1@L37-38:line:full_privilege_uninit`

> else_pair.1 may have no value yet.

The judge reported “L37-38: on the ways a program can take else_pair.1 has its value”.

```rust
  31      }
  32  }
  33
  34  fn after_let_else() {
  35      let else_pair = (String::from("left"), String::from("right"), false);
  36      let ((x, _, false) | (_, x, false)) = else_pair else { return };
  37      println!("{x}");
  38  }
  39
  40  fn before_try(keep_going: Option<()>) -> Option<()> {
  41      let pending = (String::from("left"), String::from("right"), String::from("untouched"));
  42      let ((x, _, _) | (_, x, _)) = pending;
  43      keep_going?;
```

## 93. `ref/read-programs/c2__iter_word_count.rs`

`pairs@L11-12:line:full_privilege`

> pairs holds a Vec that borrows text and what word points to.

The judge reported “L11-12: pairs borrows what word points to on no path here”.

```rust
   5      let mut counts: HashMap<&str, i32> = HashMap::new();
   6      for word in text.split(' ') {
   7          *counts.entry(word).or_insert(0) += 1;
   8      }
   9
  10      let mut pairs: Vec<(&str, i32)> = counts.into_iter().collect();
  11      pairs.sort_by(|a, b| b.1.cmp(&a.1));
  12      for (word, count) in &pairs {
  13          println!("{}: {}", word, count);
  14      }
  15
  16      let total: i32 = pairs.iter().map(|(_, count)| count).sum();
  17      println!("{} words in total", total);
```

## 94. `rustviz-plugin/tests/learner/lets_chain_borrow_and_copy.rs`

`name>form.name@L8:arrow:static_die`

> name isn’t used on this branch, so the immutable borrow of form.name ends here.

The judge reported “on a way over L8 to L9 rustc still has this loan of form.name”.

```rust
   2      name: Option<String>,
   3      age: Option<u32>,
   4  }
   5  fn main() {
   6      let form = Form { name: Some(String::from("Mia")), age: Some(30) };
   7      if let Some(name) = &form.name
   8          && let Some(age) = form.age
   9          && age >= 18
  10      {
  11          println!("{name} may enter");
  12      } else {
  13          println!("sorry");
  14      }
```

## 95. `rustviz-plugin/tests/s1_lifecycle_paths.rs`

`o@L63:dot:owner_go_out_of_scope`

> After the last pass, o goes out of scope.

The judge reported “o's scope ends on L63, not on L63”.

```rust
  57              n += b.len();
  58              continue;
  59          } else {
  60              n += 1;
  61          }
  62          n += 2;
  63      }
  64      n
  65  }
  66
  67  // Bound, moved and ended on one row: the move, not the binding's state
  68  // before the row, says why nothing is dropped at the end.
  69  fn same_row() { let t = String::from("t"); drop(t); }
```

## 96. `rustviz-plugin/tests/for_moved_mut_binding_1511.rs`

`b@L30:dot:borrow`

> The loop borrows b mutably. b stays borrowed until h is dropped on L30.

The judge reported “behind L30 the borrow is still in force: a hidden value, h keeps it”.

```rust
  24      }
  25  }
  26
  27  fn literal_head() {
  28      let mut a = String::from("a");
  29      let mut b = String::from("b");
  30      for h in [&mut a, &mut b] {
  31          take(h);
  32      }
  33      println!("{} {}", a, b);
  34  }
  35
  36  fn main() {
```

## 97. `rustviz-plugin/tests/learner/match_result_replaces_parameter.rs`

`shorten>the_temporary_String@L17:arrow:move`

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from shorten to the_temporary_String”.

```rust
  11      }
  12      text
  13  }
  14
  15  fn main() {
  16      let title = String::from("The Old Man and the Sea");
  17      println!("{}", shorten(title, 11));
  18  }
```

## 98. `rustviz-plugin/tests/fnonce_call_value_tail_1526.rs`

`s7@b10_p1@L38:dot:move+parameter`

> s7 owns a String. s7 moves to the caller.

The judge reported “rustc rejects `let _ = &s7;` behind L38 (E0382)”.

```rust
  32          _ => c3(),
  33      };
  34  }
  35
  36  fn fourth() {
  37      let s7 = String::from("hi");
  38      let c4 = move || s7;
  39      let n = 3;
  40      let t4 = if n > 1 {
  41          c4()
  42      } else {
  43          String::new()
  44      };
```

## 99. `rustviz-plugin/tests/rv3_issues/1678_closure_shared_capture_read_before_call_b.rs`

`owned@b4_p1@L4:dot:move+parameter`

> owned owns a String. owned moves into drop.

The judge reported “rustc rejects `let _ = &owned;` behind L4 (E0382)”.

```rust
   1  fn main() {
   2      let owned = String::from("owned");
   3      let s = String::from("shared");
   4      let f = || { drop(owned); s.len() };
   5      let g = f;
   6      println!("{s}");
   7      g();
   8  }
```

## 100. `rustviz-plugin/tests/edition2024/tuple_let_chain_971.rs`

`g>the_temporary_(String,_String)@b4_p1@L16:arrow:move`

> g moves to the temporary (String, String).

The judge reported “g goes into , to y, not to the temporary (String, String)”.

```rust
  10      if let (x, _) = (f, s) && x.len() > 2 {
  11          println!("{}", x);
  12      }
  13  }
  14
  15  fn tuple_chain_else(g: String, t: String) {
  16      if let (y, _) = (g, t) && y.len() > 2 {
  17          println!("{}", y);
  18      } else {
  19          println!("short");
  20      }
  21  }
  22
```
