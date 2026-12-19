"""Show the different blind readings before adjudication."""
from collections import Counter
from pathlib import Path
import csv
base=Path(__file__).parent
counts=Counter()
for row,first,second in zip(csv.reader(open(base/'cp41-revisit-rows.tsv'),delimiter='\t'),
                            open(base/'cp41-revisit.txt'),
                            csv.reader(open(base/'cp41-other-reading.tsv'),delimiter='\t'),strict=True):
    n,m,*_=first.split()
    assert row[0]==n==second[0] and len(second)==5
    counts[m,second[1]]+=1
    if (m=='R')!=(second[1]=='BOTH') or second[1]=='UNSURE':
        print(n,m,second[1],row[1],"b"+row[2],row[3],second[2])
print(counts)
