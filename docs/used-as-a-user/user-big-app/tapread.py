import re,sys
last={}
rows=[l.split(' ',2) for l in open(sys.argv[1])]
slow=[]
for t,c,what in rows:
    t=float(t)
    if what.startswith('>'):
        last.setdefault(c,[]).append((t,what.strip()))
    elif what.startswith('<'):
        q=last.get(c,[])
        if q:
            s=q.pop(0)
            if t-s[0]>0.8: slow.append((round(t-s[0],2),c,s[1][:90],what.strip()))
    elif 'closed' in what or what.startswith('!'):
        if last.get(c): slow.append(('unanswered-at-close',c,str(last[c])[:200],what.strip()))
print("slow answers",len(slow))
for s in slow[:30]: print(s)
for c,q in last.items():
    if q: print('never answered',c,q[:4])
print("requests",sum(1 for r in rows if r[2].startswith('>')))
