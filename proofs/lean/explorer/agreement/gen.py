# Writes the random systems of this directory: python3 gen.py 7 6000 <bytes|plain|sym> > <set>.systems
# Agreement.lean and checks/explorer/src/lean_agreement.rs read the lines this prints.
import random, sys
seed=int(sys.argv[1]); N=int(sys.argv[2]); mode=sys.argv[3]
r=random.Random(seed)
for _ in range(N):
    if mode in ("plain","bytes"):
        n=r.randint(1,9)
        inits=[r.randrange(n) for _ in range(r.randint(0,3))]
        edges=[]
        for _e in range(r.randint(0,18)):
            src=r.randrange(n)
            tgt=r.randrange(n+1) # n means the step refuses this move
            edges.append((src,tgt))
        bad=[s for s in range(n) if r.random()<0.12]
        depth=r.randint(0,6); states=r.randint(0,10)
        budget = r.randint(18,70) if mode=="bytes" else 1<<40
        if mode=="bytes": states=1000; depth=20; bad=[s for s in bad if r.random()<0.3]
        print("P",depth,states,budget,n,len(inits),*inits,len(edges),*[x for e in edges for x in e],len(bad),*bad)
    else:
        # A symmetric system: three record slots, values 0..2. The guard and the rule read only the multiset.
        guard=[r.random()<0.45 for _ in range(10*3*3)]
        bad=[r.random()<0.10 for _ in range(10)]
        depth=r.randint(0,7); states=r.randint(1,30)
        starts=r.choice([[(0,0,0)],[(0,0,1),(0,1,0),(1,0,0)],[(1,0,0),(0,0,1),(0,1,0)],[(0,1,2),(2,1,0),(1,0,2),(0,2,1),(2,0,1),(1,2,0)]])
        print("S",depth,states,len(starts),*[x for s in starts for x in s],*[int(g) for g in guard],*[int(b) for b in bad])
