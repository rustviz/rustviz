#!/usr/bin/env python3
# Second batch: function-level predicate mutants M26-M35 (early return guarded by RVM). usage: patch_mutants2.py DIR(.../text_oracle/v2)
import sys,os
D=os.path.join(sys.argv[1],'verify')
M=[('M26','visits.rs','fn single_entry(&self, from: Location, to: Location) -> bool {','true'),
   ('M27','visits.rs','fn normal(&self, cut: Cut) -> bool {','true'),
   ('M28','visits.rs','pub(super) fn diverging(&self, at: Location, to: Location) -> bool {','false'),
   ('M29','visits.rs','fn anchored(&self, r: &Request, cut: Cut) -> bool {','true'),
   ('M30','transfer.rs','pub(super) fn returns_intact(&self, mut at: Location) -> bool {','true'),
   ('M31','caller.rs','fn direct_use(&self, at: Location, l: Local) -> bool {','false'),
   ('M32','caller.rs','fn precedes(&self, a: Location, b: Location) -> bool {','true'),
   ('M33','delivery.rs',"fn activation_in_product(&self, issue: Location, temp: Place<'tcx>) -> bool {",'true'),
   ('M34','transfer.rs',"pub(super) fn invocation(&self, at: Location, func: &Operand<'tcx>) -> bool {",'true'),
   ('M35','caller.rs','pub(super) fn ref_pattern(&self, l: Local) -> bool {','false')]
for m,f,sig,ret in M:
    p=os.path.join(D,f); s=open(p).read(); assert s.count(sig)==1,(m,sig)
    s=s.replace(sig, sig+f' if crate::text_oracle::v2::rvm("{m}") {{ return {ret}; }}'); open(p,'w').write(s)
print('ok')
