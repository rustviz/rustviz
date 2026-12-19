"""Read the precise MIR operands for the receiver-order pins from rustc's independent -Zdump-mir."""
import os,re,sys
from pathlib import Path
root=Path(os.environ["RUNDIR"])/"big"/"phase63-mir"
def body(f):
    bb=None
    points={}
    for s in f.read_text().splitlines():
        if m:=re.fullmatch(r"    bb(\d+)(?: \(cleanup\))?: \{",s):
            bb,index=int(m[1]),0
        elif s=="    }":
            bb=None
        elif bb is not None and re.match(r"^        \S",s):
            line=s.split("//",1)[0].strip()
            if line:
                points[f"{bb}.{index}"]=line
                index+=1
    return points

def keys(points):
    return list(dict.fromkeys(s.split('/')[0] for s in points.split() if s[0].isdigit()))

pins=[
  [
    "push_len",
    "crfix2_twophase_push_len",
    "Reserve 3.4 Borrow 3.7 End 3.8/4.0 Relay 3.8/4.0 : Activate 4.1/5.0 End 4.1/5.0"
  ],
  [
    "indexed_value",
    "crfix2_twophase_index",
    "Reserve 5.4 Borrow 5.9 Relay 5.10/6.0 End 6.2/7.0 Relay 6.2/7.0 : Activate 7.1/8.0 End 7.1/8.0"
  ],
  [
    "shadowed_receiver",
    "nfix1_neon_p11_shadow_mut",
    "Reserve 4.5 Borrow 4.14 End 4.15/8.0 : Activate 10.2/11.0 End 10.2/11.0"
  ],
  [
    "saved_field",
    "nrfix2_twophase_repoint",
    "Reserve 30.13 Store 30.19 Handoff 30.19 End 30.19/30.20 Borrow 30.23 End 30.24/31.0 : Activate 31.1"
  ],
  [
    "saved_limit",
    "nrfix2_twophase_repoint",
    "Reserve 6.7 DirectLimit 6.7 Store 6.13 Handoff 6.13 End 6.13/6.14 Borrow 6.17 LastUse 6.17 End 6.18/7.0 Activate 7.1"
  ],
  [
    "returned_reborrow",
    "nfix1_neon_p03_callee_name",
    "Reserve 5.6 Activate 5.7 : Relay 5.7/6.0 End 6.6/7.0"
  ],
  [
    "prior_let",
    "1597_letchain_call_read_order",
    "Borrow 2.3 End 2.6/10.0 End 4.6/5.0 Reserve 6.4 Activate 6.5 : Relay 6.5/7.0 End 8.1/8.2"
  ],
  [
    "closure_input",
    "closure_call_mutref_var",
    "Reserve 1.12 Handoff 1.12 Activate 1.13 End 1.14/2.0"
  ],
  [
    "late_release",
    "dead_loan_note_row_1443",
    "Reserve 11.4 Activate 11.5 : Relay 11.5/12.0 End 13.1/13.2"
  ],
  [
    "reference_field",
    "tuple_struct_ref_field_1197",
    "Reserve 17.15 Activate 17.16/18.0 End 17.16/18.0"
  ],
  [
    "across_passes",
    "cursor_nested_option_box_2023",
    "Reserve 5.5 Activate 5.6 End 6.3/10.0"
  ],
  [
    "reassignment",
    "self_assign_mut_ref_1556",
    "Borrow 1.11 End 1.12/1.13 Store 1.12 Handoff 1.12"
  ],
  [
    "formatting",
    "p4_note_review",
    "Borrow 3.7 End 5.4/6.0"
  ],
  [
    "question",
    "receiver_option",
    "Reserve 0.6 Activate 0.7 Handoff 1.1 Consumed 5.2 Handoff 5.2 End 5.5/8.0 Result 6.4/7.0"
  ],
  [
    "overlapping",
    "ref_move_copy_wording",
    "Reserve 2.4 LastUse 2.4 Activate 2.5/3.0 End 2.5/3.0"
  ],
  [
    "split_question",
    "receiver_option_if",
    "1.6 1.7 2.1 6.2 6.5 7.4"
  ]
]
for k,name,points in pins:
    pertinent=keys(points)
    options=[]
    for f in sorted(root.glob(name+".*.nll.0.mir")):
        if k=="formatting" and not f.name.startswith("p4_note_review.reassigned."):
            continue
        info=body(f)
        if all(i in info for i in pertinent):
            options.append((f,info))
    assert len(options)==1,(name,len(options))
    f,info=options[0]
    print(k,f.name)
    for item in points.split():
        if item[0].isdigit():
            here,*to=item.split('/')
            if to:
                n,p=map(int,here.split('.'))
                a,z=map(int,to[0].split('.'))
                assert ((n==a and p+1==z) or (z==0 and re.search(r"\bbb"+str(a)+r"\b",info[here]))),(name,item,info[here])
            else:
                assert here in info
    for j in pertinent:
        n,p=j.split('.')
        print("  bb"+n+"["+p+"]",info[j])
    if k=="formatting":
        assert "((*_3).0: &str)" in info["3.7"] and "_print" in info["5.4"]
    if k=="overlapping":
        print("  pass",info["1.9"],info["1.10"])
    if k=="split_question":
        print("  failure end",info["7.1"])
print("Verified MIR locations from",len(pins),"pin programs or sites")
