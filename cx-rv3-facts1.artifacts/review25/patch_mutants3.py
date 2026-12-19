#!/usr/bin/env python3
# M36: classification of a loan-free owner gap ignores outstanding loans (state.rs FreeOwner classification). usage: patch_mutants3.py DIR(.../text_oracle/v2)
import sys,os
p=os.path.join(sys.argv[1],'verify','state.rs'); s=open(p).read()
old="""                            && extra_sites.iter().all(|&at|{
                                self.loans.seek_before_primary_effect(at);"""
new="""                            && extra_sites.iter().all(|&at|{
                                if crate::text_oracle::v2::rvm("M36") { return true; }
                                self.loans.seek_before_primary_effect(at);"""
assert s.count(old)==1; s=s.replace(old,new); open(p,'w').write(s); print('ok')
