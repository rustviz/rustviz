#!/usr/bin/env python3
"""
progen.py (Round 4) - Coupled depth-4 recursive grammar over 2-5 shared variables
+ explicit systematic elaboration of rustc's TyKind, PatKind, ExprKind, StmtKind,
and closure CaptureKind lists.

Deterministic & reproducible: one integer seed + weight profile -> one Rust program
and its exact variant tags. Targets ~45-75% compile rate so rustc filters out invalid
borrow interactions while surviving programs genuinely stress-test the borrow checker.
Never executes any generated program.
"""

import argparse
import copy
import json
import os
import random
import sys
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Set, Tuple

# ---------------------------------------------------------------------------
# All tracked rustc-list variants (for the Round 4 variant coverage table)
# ---------------------------------------------------------------------------

ALL_VARIANTS: List[str] = [
    # TyKind (20)
    "ty:Bool", "ty:Char", "ty:Int", "ty:Uint", "ty:Float", "ty:Str", "ty:Unit", "ty:Never",
    "ty:Tuple_1", "ty:Tuple_N", "ty:Array_fixed", "ty:Array_const_generic", "ty:Slice",
    "ty:RawPtr", "ty:Ref_nested", "ty:FnPtr_hrtb", "ty:Dynamic_trait", "ty:ImplTrait_ref",
    "ty:Alias_assoc", "ty:Adt_nested",
    # PatKind (14)
    "pat:Wild", "pat:Binding_mut", "pat:Binding_ref", "pat:Binding_ref_mut", "pat:Binding_at",
    "pat:Struct", "pat:TupleStruct", "pat:Tuple", "pat:Or_nested", "pat:Slice_mid_rest",
    "pat:Range", "pat:Lit", "pat:Path_const", "pat:Ref_deref",
    # StmtKind & ExprKind (28)
    "stmt:Let", "stmt:LetElse", "stmt:Local_deferred", "stmt:Item_inner", "stmt:Semi_and_Expr",
    "expr:Array_and_Repeat", "expr:Call_and_MethodCall", "expr:Binary_ops", "expr:Unary_and_Cast",
    "expr:If_ElseIf", "expr:IfLet_chain", "expr:Match_guard", "expr:Loop_label_break_val",
    "expr:While_and_WhileLet", "expr:For_iter", "expr:Continue_label", "expr:Return_val",
    "expr:Block_val", "expr:Struct_FRU", "expr:Field_and_Index_Range", "expr:AddrOf_and_Raw",
    "expr:Assign_and_AssignOp", "expr:Try_question", "expr:Closure", "expr:Async_and_Await",
    "expr:Unsafe_block", "expr:Swap_Replace", "expr:Scoped_Thread",
    # CaptureKind (10)
    "cap:Fn_by_ref", "cap:FnMut_by_mut_ref", "cap:FnOnce_by_move", "cap:Move_closure_owned",
    "cap:UniqueImmBorrow", "cap:Disjoint_field_mut", "cap:Disjoint_field_move",
    "cap:Through_ref_deref", "cap:Nested_closure_upvar", "cap:Async_ref_and_move",
]

DEFAULT_WEIGHTS: Dict[str, float] = {
    # Mode weights: coupled depth-4 grammar vs rustc-list stress programs
    "mode_coupled": 0.62,
    "mode_ty_list": 0.13,
    "mode_pat_list": 0.09,
    "mode_expr_list": 0.08,
    "mode_cap_list": 0.08,
    # Coupled grammar statement weights
    "st_move_or_assign": 1.6,
    "st_refill": 1.4,
    "st_borrow_imm": 1.5,
    "st_borrow_mut": 1.5,
    "st_rebind_or_reborrow": 1.5,
    "st_deref_write": 1.3,
    "st_partial_move_or_fru": 1.5,
    "st_struct_hold": 1.3,
    "st_method_or_op": 1.5,
    "st_swap_or_replace": 1.4,
    "st_closure_later": 1.6,
    "st_shadow": 1.0,
    "st_try_or_return": 1.2,
    "cf_if_else": 2.2,
    "cf_match": 2.0,
    "cf_loop": 1.9,
    "cf_let_else": 1.3,
    "cf_if_let_chain": 1.3,
    "cf_block_val": 1.2,
    "cf_closure_body": 1.6,
}

# ---------------------------------------------------------------------------
# Compact on-demand helpers
# ---------------------------------------------------------------------------

HELPER_DEFS: Dict[str, str] = {
    "Pair": (
        "struct Pair { a: String, b: String }\n"
        "impl Pair {\n"
        "    fn peek(&self) -> usize { self.a.len() }\n"
        "    fn append(&mut self, c: char) { self.a.push(c); }\n"
        "    fn into_a(self) -> String { self.a }\n"
        "}"
    ),
    "Guard": (
        "struct Guard { tag: String }\n"
        "impl Drop for Guard { fn drop(&mut self) {} }"
    ),
    "Msg": "enum Msg { Text(String), Pair(String, i32), Opt(Option<String>), Empty }",
    "DropEnum": (
        "enum DropEnum { Live(String), Done }\n"
        "impl Drop for DropEnum { fn drop(&mut self) {} }"
    ),
    "Hold": "struct Hold<'a> { r: &'a String }",
    "DropHold": (
        "struct DropHold<'a> { slot: &'a mut String }\n"
        "impl Drop for DropHold<'_> { fn drop(&mut self) {} }"
    ),
    "Show": (
        "trait Show { fn show(&self) -> usize; }\n"
        "impl Show for String { fn show(&self) -> usize { self.len() } }\n"
        "impl Show for i32 { fn show(&self) -> usize { *self as usize } }"
    ),
    "Source": (
        "trait Source { type Item; fn get(&self) -> Self::Item; }\n"
        "impl Source for String { type Item = usize; fn get(&self) -> usize { self.len() } }"
    ),
    "RawUnion": (
        "#[repr(C)]\n"
        "union RawUnion { i: i32, f: f32 }"
    ),
    "sink": "fn sink(_s: String) {}",
    "pick": "fn pick<'a>(a: &'a str, b: &'a str) -> &'a str { if a.len() >= b.len() { a } else { b } }",
    "mutate": "fn mutate(s: &mut String) { s.push('!'); }",
    "may_get": "fn may_get(ok: bool) -> Option<String> { if ok { Some(String::from(\"ok\")) } else { None } }",
    "may_fail": "fn may_fail(ok: bool) -> Result<String, i32> { if ok { Ok(String::from(\"ok\")) } else { Err(1) } }",
    "apply_fn": "fn apply_fn<F: Fn() -> usize>(f: F) -> usize { f() }",
    "apply_mut": "fn apply_mut<F: FnMut()>(mut f: F) { f(); }",
    "apply_once": "fn apply_once<F: FnOnce() -> usize>(f: F) -> usize { f() }",
    "ZERO": "const ZERO: i32 = 0;",
    "GLOBAL": "static GLOBAL: i32 = 42;",
}


# ---------------------------------------------------------------------------
# Coupled Environment over 2-5 long-lived shared variables
# ---------------------------------------------------------------------------

@dataclass
class Var:
    name: str
    ty: str
    is_mut: bool = True
    state: str = "alive"  # alive, uninit, moved, partial_a, lent_imm, lent_mut
    target: Optional[str] = None
    lenders: List[str] = field(default_factory=list)


class CoupledEnv:
    def __init__(self) -> None:
        self.vars: Dict[str, Var] = {}
        self.helpers: Set[str] = set()
        self.tags: Set[str] = set()
        self.counter: int = 0
        self.loop_labels: List[str] = []
        self.deferred_closures: List[Tuple[str, bool]] = []  # (name, is_mut_fn)

    def clone(self) -> "CoupledEnv":
        e = CoupledEnv()
        e.vars = {k: copy.deepcopy(v) for k, v in self.vars.items()}
        e.helpers = set(self.helpers)
        e.tags = set(self.tags)
        e.counter = self.counter
        e.loop_labels = list(self.loop_labels)
        e.deferred_closures = list(self.deferred_closures)
        return e

    def fresh(self, prefix: str) -> str:
        self.counter += 1
        c = f"{prefix}{self.counter}"
        while c in self.vars:
            self.counter += 1
            c = f"{prefix}{self.counter}"
        return c

    def add(self, v: Var) -> None:
        self.vars[v.name] = v

    def find(self, pred) -> List[Var]:
        return [v for v in self.vars.values() if pred(v)]

    def release(self, ref_name: str) -> None:
        rv = self.vars.get(ref_name)
        if rv and rv.target and rv.target in self.vars:
            t = self.vars[rv.target]
            if ref_name in t.lenders:
                t.lenders.remove(ref_name)
            if not t.lenders and t.state in ("lent_imm", "lent_mut"):
                t.state = "alive"

    def merge_from(self, other: "CoupledEnv") -> None:
        self.helpers |= other.helpers
        self.tags |= other.tags
        for name, v in self.vars.items():
            ov = other.vars.get(name)
            if ov is None:
                continue
            if v.state != ov.state:
                pair = {v.state, ov.state}
                if "moved" in pair or "uninit" in pair:
                    v.state = "moved"  # conservative so outer code refills or drops cleanly
                elif "partial_a" in pair:
                    v.state = "partial_a"
                elif "lent_mut" in pair:
                    v.state = "lent_mut"
                elif "lent_imm" in pair:
                    v.state = "lent_imm"


def _tag_ty(env: CoupledEnv, ty: str) -> None:
    m = {
        "String": "ty:Adt_nested", "Vec<i32>": "ty:Adt_nested", "Pair": "ty:Adt_nested",
        "Box<Pair>": "ty:Adt_nested", "Option<String>": "ty:Adt_nested",
        "Result<String, i32>": "ty:Adt_nested", "Msg": "ty:Adt_nested",
        "Guard": "ty:Adt_nested", "i32": "ty:Int", "bool": "ty:Bool",
        "usize": "ty:Uint", "[String; 2]": "ty:Array_fixed", "(String, String)": "ty:Tuple_N",
    }
    if ty in m:
        env.tags.add(m[ty])


def _val_expr(rng: random.Random, ty: str, env: CoupledEnv) -> str:
    w = rng.choice(["a", "hi", "ok", "rs", "go"])
    if ty == "String":
        return f'String::from("{w}")'
    if ty == "Vec<i32>":
        env.tags.add("expr:Array_and_Repeat")
        return f"vec![{rng.randint(1, 4)}, {rng.randint(5, 9)}]"
    if ty == "Pair":
        env.helpers.add("Pair")
        return f'Pair {{ a: String::from("{w}"), b: String::from("b") }}'
    if ty == "Box<Pair>":
        env.helpers.add("Pair")
        return f'Box::new(Pair {{ a: String::from("{w}"), b: String::from("b") }})'
    if ty == "Option<String>":
        return f'if flag {{ Some(String::from("{w}")) }} else {{ None }}'
    if ty == "Result<String, i32>":
        return f'if flag {{ Ok(String::from("{w}")) }} else {{ Err(1) }}'
    if ty == "Msg":
        env.helpers.add("Msg")
        return f'if flag {{ Msg::Text(String::from("{w}")) }} else {{ Msg::Pair(String::from("b"), 2) }}'
    if ty == "Guard":
        env.helpers.add("Guard")
        return f'Guard {{ tag: String::from("{w}") }}'
    if ty == "(String, String)":
        env.tags.add("ty:Tuple_N")
        return f'(String::from("{w}"), String::from("b"))'
    if ty == "[String; 2]":
        env.tags.add("ty:Array_fixed")
        return f'[String::from("{w}"), String::from("b")]'
    if ty == "i32":
        return str(rng.randint(1, 5))
    return f'String::from("{w}")'


# ---------------------------------------------------------------------------
# MODE A: Recursive coupled statement grammar over shared 2-5 vars (depth 1..4)
# ---------------------------------------------------------------------------

def gen_coupled_leaf(
    rng: random.Random, env: CoupledEnv, ind: str, ret_mode: str, in_loop: bool, wmap: Dict[str, float]
) -> List[str]:
    ops = [
        "st_move_or_assign", "st_refill", "st_borrow_imm", "st_borrow_mut",
        "st_rebind_or_reborrow", "st_deref_write", "st_partial_move_or_fru",
        "st_struct_hold", "st_method_or_op", "st_swap_or_replace",
        "st_closure_later", "st_shadow", "st_try_or_return",
    ]
    probs = [max(0.01, wmap.get(k, 1.0)) for k in ops]
    choice = rng.choices(ops, weights=probs, k=1)[0]

    # Small controlled chance (12%) to try an optimistic borrow/move even if env thinks it might conflict,
    # keeping compile share around 45-75% and discovering genuinely tricky NLL/polonius/branch edge cases!
    aggressive = rng.random() < 0.24

    if choice == "st_move_or_assign":
        strs = env.find(lambda v: v.ty == "String" and (v.state == "alive" or aggressive))
        if len(strs) >= 2 and rng.random() < 0.5:
            src, dst = rng.sample(strs, 2)
            if dst.is_mut:
                env.tags.add("expr:Assign_and_AssignOp")
                src.state = "moved"
                dst.state = "alive"
                return [f"{ind}{dst.name} = {src.name};"]
        if strs:
            v = rng.choice(strs)
            if in_loop and not v.is_mut and not aggressive:
                env.tags.add("expr:Call_and_MethodCall")
                return [f"{ind}let _ = {v.name}.len();"]
            env.helpers.add("sink")
            env.tags.add("expr:Call_and_MethodCall")
            v.state = "moved"
            if in_loop and v.is_mut and rng.random() < 0.7:
                v.state = "alive"
                env.tags.add("expr:Assign_and_AssignOp")
                return [f"{ind}sink({v.name});", f'{ind}{v.name} = String::from("re");']
            return [f"{ind}sink({v.name});"]

    if choice == "st_refill":
        dead = env.find(lambda v: v.is_mut and v.state in ("moved", "uninit", "partial_a"))
        if dead:
            v = rng.choice(dead)
            env.tags.add("expr:Assign_and_AssignOp")
            if v.state == "partial_a":
                v.state = "alive"
                if v.ty == "Pair":
                    return [f'{ind}{v.name}.a = String::from("refill");']
                if v.ty == "Box<Pair>":
                    return [f'{ind}(*{v.name}).a = String::from("refill");']
                return [f'{ind}{v.name}.0 = String::from("refill");']
            v.state = "alive"
            return [f"{ind}{v.name} = {_val_expr(rng, v.ty, env)};"]
        # Overwrite a live mut String/i32
        muts = env.find(lambda v: v.is_mut and v.state == "alive" and v.ty in ("String", "i32"))
        if muts:
            v = rng.choice(muts)
            env.tags.add("expr:Assign_and_AssignOp")
            if v.ty == "i32":
                env.tags.add("expr:Binary_ops")
                return [f"{ind}{v.name} += 1;"]
            return [f'{ind}{v.name} = String::from("ow");']

    if choice == "st_borrow_imm":
        cands = env.find(lambda v: v.ty in ("String", "Vec<i32>", "Pair") and (v.state in ("alive", "lent_imm") or aggressive))
        if cands:
            t = rng.choice(cands)
            r = env.fresh("r")
            is_m = rng.random() < 0.45
            kw = "let mut" if is_m else "let"
            env.tags.update(["stmt:Let", "expr:AddrOf_and_Raw"])
            t.state = "lent_imm"
            t.lenders.append(r)
            env.add(Var(r, f"&{t.ty}", is_mut=is_m, target=t.name))
            if rng.random() < 0.4:
                env.release(r)
                read = f"{r}.peek()" if t.ty == "Pair" else f"{r}.len()"
                return [f"{ind}{kw} {r} = &{t.name};", f"{ind}let _ = {read};"]
            return [f"{ind}{kw} {r} = &{t.name};"]

    if choice == "st_borrow_mut":
        cands = env.find(lambda v: v.is_mut and v.ty in ("String", "Vec<i32>", "Pair") and (v.state == "alive" or aggressive))
        if cands:
            t = rng.choice(cands)
            m = env.fresh("m")
            is_m = rng.random() < 0.45
            kw = "let mut" if is_m else "let"
            env.tags.update(["stmt:Let", "expr:AddrOf_and_Raw"])
            t.state = "lent_mut"
            t.lenders.append(m)
            env.add(Var(m, f"&mut {t.ty}", is_mut=is_m, target=t.name))
            act = f"{m}.push('!');" if t.ty == "String" else (f"{m}.push(1);" if t.ty == "Vec<i32>" else f"{m}.append('!');")
            if rng.random() < 0.45:
                env.release(m)
                return [f"{ind}{kw} {m} = &mut {t.name};", f"{ind}{act}"]
            return [f"{ind}{kw} {m} = &mut {t.name};"]

    if choice == "st_rebind_or_reborrow":
        refs = env.find(lambda v: v.ty in ("&String", "&mut String") and v.state == "alive")
        if refs:
            rv = rng.choice(refs)
            if rv.is_mut and rng.random() < 0.55:
                # Rebind `r` to another shared String!
                strs = env.find(lambda v: v.ty == "String" and v.name != rv.target and (v.state == "alive" or aggressive))
                if strs:
                    nt = rng.choice(strs)
                    if rv.ty == "&mut String" and nt.is_mut:
                        env.release(rv.name)
                        rv.target = nt.name
                        nt.state = "lent_mut"
                        nt.lenders.append(rv.name)
                        env.tags.update(["expr:Assign_and_AssignOp", "expr:AddrOf_and_Raw"])
                        return [f"{ind}{rv.name} = &mut {nt.name};", f"{ind}{rv.name}.push('!');"]
                    elif rv.ty == "&String":
                        env.release(rv.name)
                        rv.target = nt.name
                        nt.state = "lent_imm"
                        nt.lenders.append(rv.name)
                        env.tags.update(["expr:Assign_and_AssignOp", "expr:AddrOf_and_Raw"])
                        return [f"{ind}{rv.name} = &{nt.name};", f"{ind}let _ = {rv.name}.len();"]
            # Reborrow `&*r` or `&mut *r`
            rb = env.fresh("rb")
            env.tags.update(["expr:AddrOf_and_Raw", "expr:Unary_and_Cast"])
            if rv.ty == "&mut String":
                env.release(rv.name)
                return [f"{ind}let {rb} = &mut *{rv.name};", f"{ind}{rb}.push('r');"]
            env.release(rv.name)
            return [f"{ind}let {rb} = &*{rv.name};", f"{ind}let _ = {rb}.len();"]

    if choice == "st_deref_write":
        mrefs = env.find(lambda v: v.ty == "&mut String" and v.state == "alive")
        if mrefs:
            m = rng.choice(mrefs)
            env.tags.update(["expr:Assign_and_AssignOp", "expr:Unary_and_Cast"])
            env.release(m.name)
            return [f'{ind}*{m.name} = String::from("dw");']
        strs = env.find(lambda v: v.ty == "String" and v.is_mut and v.state == "alive")
        if strs:
            t = rng.choice(strs)
            m = env.fresh("dm")
            env.tags.update(["expr:Assign_and_AssignOp", "expr:Unary_and_Cast"])
            return [f"{ind}let {m} = &mut {t.name};", f'{ind}*{m} = String::from("dw");']

    if choice == "st_partial_move_or_fru":
        pairs = env.find(lambda v: v.ty in ("Pair", "Box<Pair>", "(String, String)") and v.state == "alive")
        if pairs:
            p = rng.choice(pairs)
            if p.ty == "Pair" and rng.random() < 0.45:
                # Struct update syntax (FRU): `Pair { a: ..., ..p }` moves `p.b`!
                env.tags.update(["expr:Struct_FRU", "stmt:Let"])
                q = env.fresh("q")
                p.state = "partial_a"
                env.add(Var(q, "Pair", is_mut=True))
                return [f'{ind}let mut {q} = Pair {{ a: String::from("u"), ..{p.name} }};', f"{ind}let _ = {q}.peek();"]
            env.helpers.add("sink")
            env.tags.add("expr:Field_and_Index_Range")
            p.state = "partial_a"
            if p.ty == "Pair":
                return [f"{ind}sink({p.name}.a);", f"{ind}let _ = {p.name}.b.len();"]
            if p.ty == "Box<Pair>":
                return [f"{ind}sink((*{p.name}).a);", f"{ind}let _ = (*{p.name}).b.len();"]
            return [f"{ind}sink({p.name}.0);", f"{ind}let _ = {p.name}.1.len();"]

    if choice == "st_struct_hold":
        # Store shared String/borrow in Hold / DropHold / Pair and borrow it again!
        strs = env.find(lambda v: v.ty == "String" and (v.state == "alive" or aggressive))
        if strs:
            t = rng.choice(strs)
            if t.is_mut and rng.random() < 0.5:
                env.helpers.add("DropHold")
                h = env.fresh("dh")
                env.tags.update(["stmt:Let", "expr:AddrOf_and_Raw"])
                return [
                    f"{ind}let {h} = DropHold {{ slot: &mut {t.name} }};",
                    f"{ind}let _ = {h}.slot.len();",
                ]
            env.helpers.add("Hold")
            h = env.fresh("hd")
            hr = env.fresh("hr")
            env.tags.update(["stmt:Let", "expr:AddrOf_and_Raw"])
            return [
                f"{ind}let {h} = Hold {{ r: &{t.name} }};",
                f"{ind}let {hr} = &{h};",
                f"{ind}let _ = {hr}.r.len();",
            ]

    if choice == "st_method_or_op":
        strs = env.find(lambda v: v.ty == "String" and v.state == "alive")
        if len(strs) >= 2 and rng.random() < 0.45:
            a, b = rng.sample(strs, 2)
            env.tags.add("expr:Binary_ops")
            if a.is_mut and not in_loop and rng.random() < 0.5:
                return [f"{ind}{a.name} = {a.name} + &{b.name};"]
            return [f"{ind}let _ = {a.name} == {b.name};"]
        vecs = env.find(lambda v: v.ty == "Vec<i32>" and v.is_mut and v.state == "alive")
        if vecs:
            v = rng.choice(vecs)
            env.tags.update(["expr:Call_and_MethodCall", "expr:Field_and_Index_Range", "expr:Unary_and_Cast"])
            if rng.random() < 0.5:
                return [f"{ind}{v.name}.push({v.name}.len() as i32);"]
            return [f"{ind}{v.name}[0] += 1;"]
        pairs = env.find(lambda v: v.ty == "Pair" and v.is_mut and v.state == "alive")
        if pairs:
            p = rng.choice(pairs)
            env.tags.add("expr:Call_and_MethodCall")
            return [f"{ind}{p.name}.append('!');", f"{ind}let _ = {p.name}.peek();"]
        if strs:
            s = rng.choice(strs)
            env.tags.add("expr:Call_and_MethodCall")
            if s.is_mut:
                return [f"{ind}{s.name}.push('!');"]
            return [f"{ind}let _ = {s.name}.len();"]

    if choice == "st_swap_or_replace":
        mrefs = env.find(lambda v: v.ty == "&mut String" and v.is_mut and v.state == "alive")
        if len(mrefs) >= 2:
            r1, r2 = rng.sample(mrefs, 2)
            env.tags.add("expr:Swap_Replace")
            if rng.random() < 0.5:
                return [f"{ind}std::mem::swap(&mut {r1.name}, &mut {r2.name});", f"{ind}{r1.name}.push('1');", f"{ind}{r2.name}.push('2');"]
            return [f"{ind}({r1.name}, {r2.name}) = ({r2.name}, {r1.name});", f"{ind}{r1.name}.push('1');", f"{ind}{r2.name}.push('2');"]
        mstrs = env.find(lambda v: v.ty == "String" and v.is_mut and v.state == "alive")
        if len(mstrs) >= 2:
            a, b = rng.sample(mstrs, 2)
            env.tags.add("expr:Swap_Replace")
            return [f"{ind}std::mem::swap(&mut {a.name}, &mut {b.name});"]
        if mstrs:
            a = rng.choice(mstrs)
            old = env.fresh("old")
            env.tags.add("expr:Swap_Replace")
            env.add(Var(old, "String", is_mut=False))
            return [f'{ind}let {old} = std::mem::replace(&mut {a.name}, String::from("rp"));']

    if choice == "st_closure_later":
        # Capture an existing shared var in a closure and schedule calling it LATER (or call after another op!)
        strs = env.find(lambda v: v.ty == "String" and v.state == "alive")
        if strs:
            t = rng.choice(strs)
            f = env.fresh("cl")
            env.tags.add("expr:Closure")
            if t.is_mut and rng.random() < 0.5:
                env.tags.add("cap:FnMut_by_mut_ref")
                t.state = "lent_mut"
                t.lenders.append(f)
                env.deferred_closures.append((f, True))
                env.add(Var(f, "FnMut", is_mut=True, target=t.name))
                return [f"{ind}let mut {f} = || {{ {t.name}.push('c'); }};"]
            env.tags.add("cap:Fn_by_ref")
            t.state = "lent_imm"
            t.lenders.append(f)
            env.deferred_closures.append((f, False))
            env.add(Var(f, "Fn", is_mut=False, target=t.name))
            return [f"{ind}let {f} = || {t.name}.len();"]

    if choice == "st_shadow":
        cands = env.find(lambda v: v.ty in ("String", "i32") and not v.lenders)
        if cands:
            t = rng.choice(cands)
            env.tags.add("stmt:Let")
            t.state = "alive"
            if t.ty == "String":
                return [f'{ind}let mut {t.name} = String::from("sh");']
            return [f"{ind}let mut {t.name} = 7;"]

    if choice == "st_try_or_return":
        if ret_mode == "opt":
            env.helpers.add("may_get")
            env.tags.add("expr:Try_question")
            q = env.fresh("q")
            env.add(Var(q, "String", is_mut=True))
            return [f"{ind}let mut {q} = may_get(flag)?;"]
        if ret_mode == "res":
            env.helpers.add("may_fail")
            env.tags.add("expr:Try_question")
            q = env.fresh("q")
            env.add(Var(q, "String", is_mut=True))
            return [f"{ind}let mut {q} = may_fail(flag)?;"]
        if env.loop_labels and rng.random() < 0.5:
            lbl = env.loop_labels[-1]
            env.tags.add("expr:Continue_label")
            return [f"{ind}if flag {{ continue '{lbl}; }}"]

    # Fallback: read or touch an existing shared var
    alive = env.find(lambda v: v.state in ("alive", "lent_imm") and v.ty in ("String", "Vec<i32>", "Pair", "i32"))
    if alive:
        v = rng.choice(alive)
        env.tags.add("stmt:Semi_and_Expr")
        if v.ty == "Pair":
            return [f"{ind}let _ = {v.name}.peek();"]
        if v.ty == "i32":
            return [f"{ind}let _ = {v.name} + 1;"]
        return [f"{ind}let _ = {v.name}.len();"]
    return [f"{ind}let _ = flag;"]


def gen_coupled_stmts(
    rng: random.Random,
    env: CoupledEnv,
    ind: str,
    depth: int,
    max_depth: int,
    ret_mode: str,
    in_loop: bool,
    wmap: Dict[str, float],
    max_stmts: int = 3,
) -> List[str]:
    lines: List[str] = []
    n = rng.randint(1, max_stmts)
    cf_choices = ["cf_if_else", "cf_match", "cf_loop", "cf_let_else", "cf_if_let_chain", "cf_block_val", "cf_closure_body"]
    cf_probs = [max(0.01, wmap.get(k, 1.0)) for k in cf_choices]

    for _ in range(n):
        if len(lines) > 22:
            break
        # Fire a deferred closure call after intervening statements!
        if env.deferred_closures and rng.random() < 0.45:
            fn_name, is_mut_fn = env.deferred_closures.pop(0)
            env.release(fn_name)
            env.tags.add("expr:Call_and_MethodCall")
            if is_mut_fn:
                lines.append(f"{ind}{fn_name}();")
            else:
                lines.append(f"{ind}let _ = {fn_name}();")
            continue

        do_cf = (depth < max_depth) and (rng.random() < (0.65 if depth == 0 else (0.50 if depth == 1 else (0.35 if depth == 2 else 0.25))))
        if not do_cf:
            lines.extend(gen_coupled_leaf(rng, env, ind, ret_mode, in_loop, wmap))
            continue

        cf = rng.choices(cf_choices, weights=cf_probs, k=1)[0]
        inner_ind = ind + "    "

        if cf == "cf_if_else":
            env.tags.add("expr:If_ElseIf")
            e1, e2 = env.clone(), env.clone()
            b1 = gen_coupled_stmts(rng, e1, inner_ind, depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=2)
            has_else = rng.random() < 0.7
            if has_else:
                b2 = gen_coupled_stmts(rng, e2, inner_ind, depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=2)
                lines.append(f"{ind}if flag {{")
                lines.extend(b1)
                lines.append(f"{ind}}} else {{")
                lines.extend(b2)
                lines.append(f"{ind}}}")
                env.merge_from(e1)
                env.merge_from(e2)
            else:
                lines.append(f"{ind}if flag {{")
                lines.extend(b1)
                lines.append(f"{ind}}}")
                env.merge_from(e1)

        elif cf == "cf_match":
            # Match on a shared Option/Result/Msg/i32 (or bool), optionally returning a String through match!
            m_cands = env.find(lambda v: v.state == "alive" and v.ty in ("Option<String>", "Result<String, i32>", "Msg", "i32"))
            env.tags.add("expr:Match_guard")
            if m_cands:
                mv = rng.choice(m_cands)
                e1, e2 = env.clone(), env.clone()
                if mv.ty == "Option<String>":
                    b1 = gen_coupled_stmts(rng, e1, inner_ind + "    ", depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=1)
                    b2 = gen_coupled_stmts(rng, e2, inner_ind + "    ", depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=1)
                    if rng.random() < 0.5:
                        env.tags.add("pat:Binding_ref")
                        lines.extend([
                            f"{ind}match {mv.name} {{",
                            f"{inner_ind}Some(ref x) if !x.is_empty() => {{",
                            f"{inner_ind}    let _ = x.len();",
                        ] + b1 + [
                            f"{inner_ind}}}",
                            f"{inner_ind}_ => {{",
                        ] + b2 + [
                            f"{inner_ind}}}",
                            f"{ind}}}",
                        ])
                    else:
                        mv.state = "moved"
                        lines.extend([
                            f"{ind}match {mv.name} {{",
                            f"{inner_ind}Some(x) => {{",
                            f"{inner_ind}    let _ = x.len();",
                        ] + b1 + [
                            f"{inner_ind}}}",
                            f"{inner_ind}None => {{",
                        ] + b2 + [
                            f"{inner_ind}}}",
                            f"{ind}}}",
                        ])
                    env.merge_from(e1)
                    env.merge_from(e2)
                elif mv.ty == "Msg":
                    env.tags.update(["pat:Or_nested", "pat:TupleStruct", "pat:Wild"])
                    mv.state = "moved"
                    b1 = gen_coupled_stmts(rng, e1, inner_ind + "    ", depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=1)
                    lines.extend([
                        f"{ind}match {mv.name} {{",
                        f"{inner_ind}Msg::Text(x) | Msg::Pair(x, 1 | 2) if x.len() > 0 => {{",
                        f"{inner_ind}    let _ = x.len();",
                    ] + b1 + [
                        f"{inner_ind}}}",
                        f"{inner_ind}_ => {{}}",
                        f"{ind}}}",
                    ])
                    env.merge_from(e1)
                elif mv.ty == "Result<String, i32>":
                    env.tags.update(["pat:TupleStruct", "pat:Binding_ref"])
                    b1 = gen_coupled_stmts(rng, e1, inner_ind + "    ", depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=1)
                    lines.extend([
                        f"{ind}match &{mv.name} {{",
                        f"{inner_ind}Ok(x) if !x.is_empty() => {{",
                        f"{inner_ind}    let _ = x.len();",
                    ] + b1 + [
                        f"{inner_ind}}}",
                        f"{inner_ind}_ => {{}}",
                        f"{ind}}}",
                    ])
                    env.merge_from(e1)
                else:
                    env.tags.update(["pat:Range", "pat:Wild"])
                    b1 = gen_coupled_stmts(rng, e1, inner_ind + "    ", depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=1)
                    lines.extend([
                        f"{ind}match {mv.name} {{",
                        f"{inner_ind}1..=4 => {{",
                    ] + b1 + [
                        f"{inner_ind}}}",
                        f"{inner_ind}_ => {{}}",
                        f"{ind}}}",
                    ])
                    env.merge_from(e1)
            else:
                # Match returning a String value through match arms!
                e1, e2 = env.clone(), env.clone()
                b1 = gen_coupled_stmts(rng, e1, inner_ind + "    ", depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=1)
                b2 = gen_coupled_stmts(rng, e2, inner_ind + "    ", depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=1)
                res_v = env.fresh("mr")
                env.tags.update(["pat:Lit", "stmt:Let"])
                lines.extend([
                    f"{ind}let mut {res_v} = match flag {{",
                    f"{inner_ind}true => {{",
                ] + b1 + [
                    f'{inner_ind}    String::from("t")',
                    f"{inner_ind}}}",
                    f"{inner_ind}false => {{",
                ] + b2 + [
                    f'{inner_ind}    String::from("f")',
                    f"{inner_ind}}}",
                    f"{ind}}};",
                ])
                env.merge_from(e1)
                env.merge_from(e2)
                env.add(Var(res_v, "String", is_mut=True))

        elif cf == "cf_loop":
            lbl = f"l{depth}_{env.counter + 1}"
            e1 = env.clone()
            e1.loop_labels.append(lbl)
            if rng.random() < 0.5:
                env.tags.update(["expr:Loop_label_break_val", "expr:Continue_label"])
                b1 = gen_coupled_stmts(rng, e1, inner_ind, depth + 1, max_depth, ret_mode, True, wmap, max_stmts=2)
                out = env.fresh("bv")
                k = env.fresh("k")
                lines.append(f"{ind}let mut {k} = 0;")
                lines.append(f"{ind}let mut {out} = '{lbl}: loop {{")
                lines.append(f"{inner_ind}{k} += 1;")
                lines.extend(b1)
                lines.append(f"{inner_ind}if {k} < 2 && flag {{ continue '{lbl}; }}")
                lines.append(f'{inner_ind}break \'{lbl} String::from("brk");')
                lines.append(f"{ind}}};")
                env.merge_from(e1)
                env.add(Var(out, "String", is_mut=True))
            else:
                env.tags.add("expr:For_iter")
                b1 = gen_coupled_stmts(rng, e1, inner_ind, depth + 1, max_depth, ret_mode, True, wmap, max_stmts=2)
                lines.append(f"{ind}for _ in 0..2 {{")
                lines.extend(b1)
                lines.append(f"{ind}}}")
                env.merge_from(e1)

        elif cf == "cf_let_else":
            opts = env.find(lambda v: v.state == "alive" and v.ty == "Option<String>")
            if opts:
                ov = rng.choice(opts)
                ov.state = "moved"
                v = env.fresh("le")
                ret_s = "return None;" if ret_mode == "opt" else ("return Err(0);" if ret_mode == "res" else "return;")
                env.tags.add("stmt:LetElse")
                e1 = env.clone()
                b1 = gen_coupled_stmts(rng, e1, inner_ind, depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=1)
                lines.append(f"{ind}let Some({v}) = {ov.name} else {{")
                lines.extend(b1)
                lines.append(f"{inner_ind}{ret_s}")
                lines.append(f"{ind}}};")
                env.add(Var(v, "String", is_mut=False))
            else:
                lines.extend(gen_coupled_leaf(rng, env, ind, ret_mode, in_loop, wmap))

        elif cf == "cf_if_let_chain":
            opts = env.find(lambda v: v.state == "alive" and v.ty == "Option<String>")
            if opts:
                ov = rng.choice(opts)
                env.tags.update(["expr:IfLet_chain", "pat:Binding_ref"])
                e1 = env.clone()
                b1 = gen_coupled_stmts(rng, e1, inner_ind, depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=2)
                lines.append(f"{ind}if let Some(ref x) = {ov.name} && !x.is_empty() && flag {{")
                lines.append(f"{inner_ind}let _ = x.len();")
                lines.extend(b1)
                lines.append(f"{ind}}}")
                env.merge_from(e1)
            else:
                lines.extend(gen_coupled_leaf(rng, env, ind, ret_mode, in_loop, wmap))

        elif cf == "cf_block_val":
            env.tags.add("expr:Block_val")
            e1 = env.clone()
            b1 = gen_coupled_stmts(rng, e1, inner_ind, depth + 1, max_depth, ret_mode, in_loop, wmap, max_stmts=2)
            out = env.fresh("bv")
            lines.append(f"{ind}let mut {out} = {{")
            lines.extend(b1)
            lines.append(f'{inner_ind}String::from("blk")')
            lines.append(f"{ind}}};")
            env.merge_from(e1)
            env.add(Var(out, "String", is_mut=True))

        elif cf == "cf_closure_body":
            env.tags.add("expr:Closure")
            e1 = env.clone()
            b1 = gen_coupled_stmts(rng, e1, inner_ind, depth + 1, max_depth, "void", False, wmap, max_stmts=2)
            fn_v = env.fresh("cl")
            lines.append(f"{ind}let mut {fn_v} = || {{")
            lines.extend(b1)
            lines.append(f"{ind}}};")
            lines.append(f"{ind}{fn_v}();")
            env.merge_from(e1)

    return lines


def gen_mode_coupled(rng: random.Random, wmap: Dict[str, float]) -> Tuple[str, List[str]]:
    env = CoupledEnv()
    ret_roll = rng.random()
    if ret_roll < 0.22:
        ret_mode = "opt"
        fn_hdr = "pub fn run(mut s: String, flag: bool) -> Option<String> {"
        env.add(Var("s", "String", is_mut=True))
    elif ret_roll < 0.44:
        ret_mode = "res"
        fn_hdr = "pub fn run(mut s: String, flag: bool) -> Result<String, i32> {"
        env.add(Var("s", "String", is_mut=True))
    else:
        ret_mode = "void"
        fn_hdr = "pub fn run(mut s: String, flag: bool) {"
        env.add(Var("s", "String", is_mut=True))
    env.tags.update(["ty:Bool", "ty:Adt_nested"])

    body: List[str] = []
    # Declare 2 to 4 additional long-lived shared variables (total 3 to 5 shared vars!)
    pool = ["String", "Pair", "Option<String>", "Vec<i32>", "Box<Pair>", "Msg", "Result<String, i32>", "(String, String)", "i32"]
    n_shared = rng.randint(2, 4)
    chosen_tys = rng.sample(pool, n_shared)
    names_used = ["t", "p", "u", "v"]
    for idx, ty in enumerate(chosen_tys):
        nm = names_used[idx]
        is_m = rng.random() < 0.75
        kw = "let mut" if is_m else "let"
        ann = f": {ty}" if ty in ("Option<String>", "Result<String, i32>") else ""
        if idx == n_shared - 1 and ty == "String" and rng.random() < 0.25:
            # Deferred init of a shared variable!
            env.tags.add("stmt:Local_deferred")
            body.append(f"    {kw} {nm}: String;")
            env.add(Var(nm, "String", is_mut=is_m, state="uninit"))
        else:
            env.tags.add("stmt:Let")
            _tag_ty(env, ty)
            body.append(f"    {kw} {nm}{ann} = {_val_expr(rng, ty, env)};")
            env.add(Var(nm, ty, is_mut=is_m))

    # Generate deeply coupled nested statements up to depth 4!
    max_depth = rng.choice([2, 3, 3, 4])
    stmts = gen_coupled_stmts(rng, env, "    ", 0, max_depth, ret_mode, False, wmap, max_stmts=rng.randint(3, 5))
    body.extend(stmts)

    # Flush any remaining deferred closures so they are actually called!
    for fn_name, is_mut_fn in env.deferred_closures:
        env.release(fn_name)
        body.append(f"    {fn_name}();" if is_mut_fn else f"    let _ = {fn_name}();")

    if ret_mode == "opt":
        alive_s = env.find(lambda v: v.ty == "String" and v.state == "alive")
        env.tags.add("expr:Return_val")
        body.append(f"    Some({alive_s[0].name})" if alive_s else '    Some(String::from("end"))')
    elif ret_mode == "res":
        alive_s = env.find(lambda v: v.ty == "String" and v.state == "alive")
        env.tags.add("expr:Return_val")
        body.append(f"    Ok({alive_s[0].name})" if alive_s else '    Ok(String::from("end"))')

    top: List[str] = []
    for h in sorted(env.helpers):
        top.extend(HELPER_DEFS[h].splitlines())
    lines = top + [fn_hdr] + body + ["}"]
    return "\n".join(lines) + "\n", sorted(env.tags)


# ---------------------------------------------------------------------------
# MODE B: Explicit elaboration of rustc's TyKind, PatKind, ExprKind/StmtKind, CaptureKind
# ---------------------------------------------------------------------------

def gen_mode_ty_list(rng: random.Random) -> Tuple[str, List[str]]:
    """Every TyKind in every spelling and nested in each other."""
    case = rng.choice([
        "hrtb_fn_ptr", "impl_fn_ref", "dyn_send_ref", "array_const_generic",
        "tuple_1_and_nested", "never_and_unit", "raw_ptrs_and_union",
        "assoc_type_and_slice", "nested_refs_and_box_slice", "primitives_all",
    ])
    if case == "hrtb_fn_ptr":
        src = (
            "fn pick<'a>(a: &'a str) -> &'a str { a }\n"
            "pub fn run(mut s: String, flag: bool) {\n"
            "    let f: for<'a> fn(&'a str) -> &'a str = pick;\n"
            "    let r = f(&s);\n"
            "    let g: fn(String) -> usize = |x| x.len();\n"
            "    if flag { let _ = r.len(); }\n"
            "    s.push('!');\n"
            "    let _ = g(s);\n"
            "}\n"
        )
        return src, ["ty:FnPtr_hrtb", "ty:Str", "ty:Uint", "ty:Bool", "expr:Closure", "expr:If_ElseIf"]

    if case == "impl_fn_ref":
        src = (
            "fn use_cb<'a>(s: &'a String, cb: &'a (impl Fn(&String) -> usize + 'a)) -> usize {\n"
            "    cb(s)\n"
            "}\n"
            "pub fn run(mut s: String) {\n"
            "    let cb = |x: &String| x.len();\n"
            "    let n = use_cb(&s, &cb);\n"
            "    s.push('!');\n"
            "    let _ = (n, s.len());\n"
            "}\n"
        )
        return src, ["ty:ImplTrait_ref", "ty:Uint", "ty:Tuple_N", "expr:Closure", "expr:Call_and_MethodCall"]

    if case == "dyn_send_ref":
        src = (
            "trait Show { fn show(&self) -> usize; }\n"
            "impl Show for String { fn show(&self) -> usize { self.len() } }\n"
            "fn inspect_dyn<'a>(d: &'a (dyn Show + Send), b: Box<dyn Show + 'a>) -> usize {\n"
            "    d.show() + b.show()\n"
            "}\n"
            "pub fn run(mut s: String) {\n"
            "    let b: Box<dyn Show> = Box::new(String::from(\"b\"));\n"
            "    let r: &(dyn Show + Send) = &s;\n"
            "    let _ = inspect_dyn(r, b);\n"
            "    s.push('!');\n"
            "}\n"
        )
        return src, ["ty:Dynamic_trait", "ty:Uint", "ty:Adt_nested", "expr:Call_and_MethodCall"]

    if case == "array_const_generic":
        src = (
            "fn count_all<const N: usize>(mut arr: [String; N], flag: bool) -> usize {\n"
            "    let mut total = 0usize;\n"
            "    for item in &mut arr {\n"
            "        if flag { item.push('!'); }\n"
            "        total += item.len();\n"
            "    }\n"
            "    total\n"
            "}\n"
            "pub fn run(flag: bool) {\n"
            "    let a = [String::from(\"a\"), String::from(\"b\")];\n"
            "    let _ = count_all(a, flag);\n"
            "}\n"
        )
        return src, ["ty:Array_const_generic", "ty:Array_fixed", "ty:Uint", "ty:Bool", "expr:For_iter"]

    if case == "tuple_1_and_nested":
        src = (
            "pub fn run(mut s: String, flag: bool) {\n"
            "    let mut one: (String,) = (s,);\n"
            "    let r: &mut (String,) = &mut one;\n"
            "    r.0.push('!');\n"
            "    let nested: Vec<Option<(&str, (i32,))>> = vec![Some((&one.0, (1,)))];\n"
            "    if flag { let _ = nested.len(); }\n"
            "    let (taken,) = one;\n"
            "    let _ = taken.len();\n"
            "}\n"
        )
        return src, ["ty:Tuple_1", "ty:Tuple_N", "ty:Adt_nested", "ty:Str", "ty:Int", "pat:Tuple"]

    if case == "never_and_unit":
        src = (
            "fn diverge() -> ! { loop {} }\n"
            "pub fn run(mut s: String, flag: bool) -> () {\n"
            "    let u: () = ();\n"
            "    let _len: usize = if flag {\n"
            "        s.len()\n"
            "    } else if s.is_empty() {\n"
            "        diverge()\n"
            "    } else {\n"
            "        s.push('!');\n"
            "        s.len()\n"
            "    };\n"
            "    let _ = (u, s);\n"
            "}\n"
        )
        return src, ["ty:Never", "ty:Unit", "ty:Bool", "expr:If_ElseIf"]

    if case == "raw_ptrs_and_union":
        src = (
            "#[repr(C)]\n"
            "union RawUnion { i: i32, f: f32 }\n"
            "pub fn run(mut s: String) {\n"
            "    let mut n: i32 = 10;\n"
            "    let pc: *const i32 = &raw const n;\n"
            "    let pm: *mut String = &raw mut s;\n"
            "    n += 1;\n"
            "    let u = RawUnion { i: n };\n"
            "    let val = unsafe { *pc + u.i };\n"
            "    let _ = (pm.is_null(), val, s.len());\n"
            "}\n"
        )
        return src, ["ty:RawPtr", "ty:Adt_nested", "ty:Int", "ty:Float", "expr:AddrOf_and_Raw", "expr:Unsafe_block"]

    if case == "assoc_type_and_slice":
        src = (
            "trait Source { type Item; fn get(&self) -> Self::Item; }\n"
            "impl Source for String { type Item = usize; fn get(&self) -> usize { self.len() } }\n"
            "fn query<T: Source>(x: &T) -> T::Item { x.get() }\n"
            "pub fn run(mut v: Vec<String>) {\n"
            "    let sl: &mut [String] = &mut v[..];\n"
            "    if let Some(first) = sl.first_mut() { first.push('!'); }\n"
            "    let bx: Box<[String]> = v.into_boxed_slice();\n"
            "    let _ = bx.first().map(|s| query(s));\n"
            "}\n"
        )
        return src, ["ty:Alias_assoc", "ty:Slice", "ty:Uint", "expr:Closure", "expr:Field_and_Index_Range"]

    if case == "nested_refs_and_box_slice":
        src = (
            "fn peel<'a, 'b>(r: &'a mut &'b String) -> &'b str {\n"
            "    r.as_str()\n"
            "}\n"
            "pub fn run(a: String, b: String, flag: bool) {\n"
            "    let mut r1: &String = &a;\n"
            "    let rr: &mut &String = &mut r1;\n"
            "    if flag { *rr = &b; }\n"
            "    let s = peel(rr);\n"
            "    let _ = s.len();\n"
            "}\n"
        )
        return src, ["ty:Ref_nested", "ty:Str", "ty:Bool", "expr:Assign_and_AssignOp"]

    # primitives_all
    src = (
        "pub fn run(flag: bool) {\n"
        "    let c: char = 'z';\n"
        "    let x: f64 = 2.5;\n"
        "    let i: i32 = -3;\n"
        "    let u: usize = (i + 5) as usize;\n"
        "    let mut s = String::from(\"p\");\n"
        "    if flag { s.push(c); }\n"
        "    let _ = (x, u, s.len());\n"
        "}\n"
    )
    return src, ["ty:Char", "ty:Float", "ty:Int", "ty:Uint", "ty:Bool", "expr:Unary_and_Cast"]


def gen_mode_pat_list(rng: random.Random) -> Tuple[str, List[str]]:
    """Every PatKind: nested or-patterns, slice with `..` in middle, ref mut, `@`, ranges, consts, struct, ref."""
    case = rng.choice([
        "slice_mid_rest_and_at", "nested_or_and_ref_mut", "struct_at_and_ref",
        "range_const_lit_and_ref_deref", "tuple_nested_and_mut_bind",
    ])
    if case == "slice_mid_rest_and_at":
        src = (
            "pub fn run(mut v: Vec<String>) {\n"
            "    match v.as_mut_slice() {\n"
            "        [first, mid @ .., last] if !first.is_empty() => {\n"
            "            first.push('a');\n"
            "            last.push('z');\n"
            "            let _ = mid.len();\n"
            "        }\n"
            "        [only] => only.push('!'),\n"
            "        _ => {}\n"
            "    }\n"
            "    let _ = v.len();\n"
            "}\n"
        )
        return src, ["pat:Slice_mid_rest", "pat:Binding_at", "pat:Wild", "expr:Match_guard", "ty:Slice"]

    if case == "nested_or_and_ref_mut":
        src = (
            "enum E { A(Option<String>), B(String), C(i32) }\n"
            "pub fn run(mut e: E, flag: bool) {\n"
            "    match e {\n"
            "        E::A(Some(ref mut s)) | E::B(ref mut s) if flag => {\n"
            "            s.push('!');\n"
            "        }\n"
            "        E::A(None) | E::C(1 | 2) => {}\n"
            "        _ => {}\n"
            "    }\n"
            "    let _ = e;\n"
            "}\n"
        )
        return src, ["pat:Or_nested", "pat:Binding_ref_mut", "pat:TupleStruct", "pat:Lit", "pat:Wild", "expr:Match_guard"]

    if case == "struct_at_and_ref":
        src = (
            "struct Pair { a: String, b: String }\n"
            "pub fn run(p: Pair) {\n"
            "    match p {\n"
            "        ref whole @ Pair { a: ref a1, .. } if a1.len() > 1 => {\n"
            "            let _ = whole.b.len();\n"
            "        }\n"
            "        Pair { a, b } => {\n"
            "            let _ = a.len() + b.len();\n"
            "        }\n"
            "    }\n"
            "}\n"
        )
        return src, ["pat:Struct", "pat:Binding_at", "pat:Binding_ref", "expr:Match_guard"]

    if case == "range_const_lit_and_ref_deref":
        src = (
            "const ZERO: i32 = 0;\n"
            "pub fn run(n: &i32, mut s: String) {\n"
            "    match n {\n"
            "        &ZERO => s.push('0'),\n"
            "        &(k @ 1..=5) => {\n"
            "            let _ = k;\n"
            "            s.push('r');\n"
            "        }\n"
            "        &_ => {}\n"
            "    }\n"
            "    let _ = s.len();\n"
            "}\n"
        )
        return src, ["pat:Path_const", "pat:Range", "pat:Binding_at", "pat:Ref_deref", "pat:Wild", "expr:Match_guard"]

    src = (
        "pub fn run(mut pair: (String, (i32,)), flag: bool) {\n"
        "    let (mut s, (n,)) = pair;\n"
        "    if flag { s.push('!'); }\n"
        "    let _ = (s.len(), n);\n"
        "}\n"
    )
    return src, ["pat:Tuple", "pat:Binding_mut", "ty:Tuple_1", "ty:Tuple_N", "stmt:Let"]


def gen_mode_expr_list(rng: random.Random) -> Tuple[str, List[str]]:
    """Explicit rare ExprKind & StmtKind combinations: inner items, async fn + .await, FRU, while-let, scoped threads, unsafe."""
    case = rng.choice([
        "inner_item_and_repeat", "async_fn_await", "while_let_and_fru", "scoped_thread_coupled",
    ])
    if case == "inner_item_and_repeat":
        src = (
            "pub fn run(mut s: String, flag: bool) {\n"
            "    const STEP: usize = 2;\n"
            "    fn bump(x: &mut String) { x.push('!'); }\n"
            "    let mut counts = [0i32; 4];\n"
            "    if flag { bump(&mut s); }\n"
            "    counts[0] += (s.len() + STEP) as i32;\n"
            "    let _ = counts;\n"
            "}\n"
        )
        return src, ["stmt:Item_inner", "expr:Array_and_Repeat", "expr:Unary_and_Cast", "expr:Call_and_MethodCall"]

    if case == "async_fn_await":
        src = (
            "async fn measure(s: &str) -> usize { s.len() }\n"
            "pub async fn run(mut s: String, flag: bool) -> usize {\n"
            "    let r = &s;\n"
            "    let n = measure(r).await;\n"
            "    let fut = async move {\n"
            "        if flag { s.push('!'); }\n"
            "        s.len()\n"
            "    };\n"
            "    n + fut.await\n"
            "}\n"
        )
        return src, ["expr:Async_and_Await", "cap:Async_ref_and_move", "ty:Str", "ty:Uint"]

    if case == "while_let_and_fru":
        src = (
            "struct Pair { a: String, b: String }\n"
            "pub fn run(mut v: Vec<String>) {\n"
            "    let mut p = Pair { a: String::from(\"a\"), b: String::from(\"b\") };\n"
            "    while let Some(top) = v.pop() {\n"
            "        p = Pair { a: top, ..p };\n"
            "    }\n"
            "    let _ = p.a.len() + p.b.len();\n"
            "}\n"
        )
        return src, ["expr:While_and_WhileLet", "expr:Struct_FRU", "expr:Assign_and_AssignOp"]

    src = (
        "pub fn run(mut v: Vec<String>) {\n"
        "    let mut extra = String::from(\"e\");\n"
        "    std::thread::scope(|sc| {\n"
        "        sc.spawn(|| { for s in &v { let _ = s.len(); } });\n"
        "        sc.spawn(|| { extra.push('!'); });\n"
        "    });\n"
        "    v.push(extra);\n"
        "    let _ = v.len();\n"
        "}\n"
    )
    return src, ["expr:Scoped_Thread", "expr:For_iter", "cap:Fn_by_ref", "cap:FnMut_by_mut_ref"]


def gen_mode_cap_list(rng: random.Random) -> Tuple[str, List[str]]:
    """Every kind of capture in every kind of closure, of fields and through references."""
    case = rng.choice([
        "unique_imm_capture", "disjoint_field_move", "disjoint_field_mut",
        "capture_through_ref_and_box", "nested_closure_upvar", "move_closure_and_fnonce",
    ])
    if case == "unique_imm_capture":
        src = (
            "pub fn run(mut s: String) {\n"
            "    let r = &mut s;\n"
            "    let mut f = || {\n"
            "        *r = String::from(\"u\");\n"
            "    };\n"
            "    f();\n"
            "    let _ = s.len();\n"
            "}\n"
        )
        return src, ["cap:UniqueImmBorrow", "expr:Closure", "expr:Assign_and_AssignOp", "expr:Unary_and_Cast"]

    if case == "disjoint_field_move":
        src = (
            "struct Pair { a: String, b: String }\n"
            "pub fn run() {\n"
            "    let p = Pair { a: String::from(\"a\"), b: String::from(\"b\") };\n"
            "    let f = || {\n"
            "        let taken = p.a;\n"
            "        taken.len()\n"
            "    };\n"
            "    let _ = p.b.len();\n"
            "    let _ = f();\n"
            "}\n"
        )
        return src, ["cap:Disjoint_field_move", "cap:FnOnce_by_move", "expr:Closure", "expr:Field_and_Index_Range"]

    if case == "disjoint_field_mut":
        src = (
            "struct Pair { a: String, b: String }\n"
            "pub fn run() {\n"
            "    let mut p = Pair { a: String::from(\"a\"), b: String::from(\"b\") };\n"
            "    let mut f = || {\n"
            "        p.a.push('!');\n"
            "    };\n"
            "    let r = &p.b;\n"
            "    let _ = r.len();\n"
            "    f();\n"
            "    let _ = p.a.len() + p.b.len();\n"
            "}\n"
        )
        return src, ["cap:Disjoint_field_mut", "cap:FnMut_by_mut_ref", "expr:Closure", "expr:Field_and_Index_Range"]

    if case == "capture_through_ref_and_box":
        src = (
            "struct Pair { a: String, b: String }\n"
            "pub fn run(mut bp: Box<Pair>, r: &mut String) {\n"
            "    let mut f = || {\n"
            "        (*bp).a.push('!');\n"
            "        r.push('?');\n"
            "    };\n"
            "    let _ = (*bp).b.len();\n"
            "    f();\n"
            "}\n"
        )
        return src, ["cap:Through_ref_deref", "cap:Disjoint_field_mut", "expr:Closure", "expr:Unary_and_Cast"]

    if case == "nested_closure_upvar":
        src = (
            "pub fn run(mut s: String, flag: bool) {\n"
            "    let mut outer = || {\n"
            "        let mut inner = || {\n"
            "            if flag { s.push('!'); }\n"
            "            s.len()\n"
            "        };\n"
            "        inner() + 1\n"
            "    };\n"
            "    let _ = outer();\n"
            "    let _ = s.len();\n"
            "}\n"
        )
        return src, ["cap:Nested_closure_upvar", "cap:FnMut_by_mut_ref", "expr:Closure", "expr:If_ElseIf"]

    src = (
        "fn apply_once<F: FnOnce() -> usize>(f: F) -> usize { f() }\n"
        "pub fn run(s: String, mut t: String) {\n"
        "    let f = move || {\n"
        "        t.push_str(&s);\n"
        "        t.len()\n"
        "    };\n"
        "    let _ = apply_once(f);\n"
        "}\n"
    )
    return src, ["cap:Move_closure_owned", "cap:FnOnce_by_move", "expr:Closure", "expr:Call_and_MethodCall"]


# ---------------------------------------------------------------------------
# Entry point: one seed + weights -> one program (5 to 45 lines) + tags
# ---------------------------------------------------------------------------

def _vary_mode_b(rng: random.Random, src: str, tags: List[str]) -> Tuple[str, List[str]]:
    """Inject random live-variable & control-flow perturbations into Mode B so every seed is distinct."""
    lines = src.splitlines()
    # Find `pub fn run(` or `pub async fn run(` body
    start_idx = next((i for i, l in enumerate(lines) if l.startswith(("pub fn run(", "pub async fn run("))), None)
    if start_idx is None:
        return src, tags
    tags_s = set(tags)
    roll = rng.randint(0, 4)
    if roll == 1 and "async fn run" not in lines[start_idx] and "-> ()" not in lines[start_idx]:
        # Add an extra coupled outer String moved/borrowed around the body
        extra_pre = [
            '    let mut _ext = String::from("e");',
            "    let _er = &_ext;",
            "    let _ = _er.len();",
        ]
        extra_post = ["    _ext.push('!');"]
        lines = lines[: start_idx + 1] + extra_pre + lines[start_idx + 1 : -1] + extra_post + [lines[-1]]
        tags_s.add("expr:AddrOf_and_Raw")
    elif roll == 2 and "flag: bool" in lines[start_idx]:
        # Wrap a trailing borrow+mut over a fresh local with `if flag`
        extra_post = [
            '    let mut _k = String::from("k");',
            "    if flag { drop(_k); }",
        ]
        lines = lines[:-1] + extra_post + [lines[-1]]
        tags_s.add("expr:If_ElseIf")
    elif roll == 3 and "flag: bool" in lines[start_idx] and "async fn run" not in lines[start_idx]:
        # Add a nested closure reading flag + mutating local
        extra_post = [
            "    let mut _c = 0i32;",
            "    let mut _f = || { if flag { _c += 1; } };",
            "    _f();",
        ]
        lines = lines[:-1] + extra_post + [lines[-1]]
        tags_s.update(["expr:Closure", "cap:FnMut_by_mut_ref"])
    elif roll == 4:
        # Rename string literals / numbers slightly and add a scoped block
        src2 = src.replace('"a"', f'"{rng.choice(["aa", "x", "p", "q"])}"', 1)
        return src2, sorted(tags_s)
    return "\n".join(lines) + "\n", sorted(tags_s)


def generate_program(seed: int, weights: Optional[Dict[str, float]] = None) -> Tuple[str, List[str]]:
    rng = random.Random(seed)
    wmap = dict(DEFAULT_WEIGHTS)
    if weights:
        wmap.update(weights)

    modes = ["mode_coupled", "mode_ty_list", "mode_pat_list", "mode_expr_list", "mode_cap_list"]
    m_probs = [max(0.0, float(wmap.get(m, 0.1))) for m in modes]
    mode = rng.choices(modes, weights=m_probs, k=1)[0]

    if mode == "mode_ty_list":
        s, t = gen_mode_ty_list(rng)
        return _vary_mode_b(rng, s, t)
    if mode == "mode_pat_list":
        s, t = gen_mode_pat_list(rng)
        return _vary_mode_b(rng, s, t)
    if mode == "mode_expr_list":
        s, t = gen_mode_expr_list(rng)
        return _vary_mode_b(rng, s, t)
    if mode == "mode_cap_list":
        s, t = gen_mode_cap_list(rng)
        return _vary_mode_b(rng, s, t)
    return gen_mode_coupled(rng, wmap)


def main() -> None:
    ap = argparse.ArgumentParser(description="Generate coupled depth-4 & rustc-list Rust programs.")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--count", type=int, default=1)
    ap.add_argument("--weights", type=str, default=None)
    ap.add_argument("--out-dir", type=str, default=None)
    args = ap.parse_args()

    w = json.load(open(args.weights)) if args.weights else None
    if args.out_dir:
        os.makedirs(args.out_dir, exist_ok=True)
        for s in range(args.seed, args.seed + args.count):
            src, _ = generate_program(s, w)
            with open(os.path.join(args.out_dir, f"p_{s:06d}.rs"), "w", encoding="utf-8") as fp:
                fp.write(src)
    else:
        for s in range(args.seed, args.seed + args.count):
            src, tags = generate_program(s, w)
            if args.count > 1:
                sys.stdout.write(f"// === seed {s} ({', '.join(tags)}) ===\n")
            sys.stdout.write(src)


if __name__ == "__main__":
    main()
