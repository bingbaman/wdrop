"""Compute shot and type timing with Cinetic Studio 3.1. Supply its scripts directory."""
from pathlib import Path
import sys,json,math
sys.path.insert(0,sys.argv[1])
from motion import exchange,sweep,center_mark,Polyline
fps=60
events=[
# start,arrival,source,control 1,control 2,destination
(0.13,1.34,(410,526),(573,308),(1150,738),(1505,526)),
(2.56,3.86,(1505,526),(1475,167),(582,760),(868,529)),
(6.55,8.26,(868,529),(1575,630),(1306,90),(667,502)),
(11.32,12.94,(667,502),(185,831),(1675,212),(1258,536)),
(15.14,16.24,(1258,536),(1239,156),(508,339),(497,536)),
(18.40,19.43,(1425,536),(1559,406),(1107,318),(960,366))]
def curve(a,b,c,d):
    return Polyline([tuple((1-u)**3*v+3*u*(1-u)**2*w+3*u*u*(1-u)*x+u**3*y for v,w,x,y in zip(a,b,c,d)) for u in [i/240 for i in range(241)]])
tracks=[(a,b,curve(*pts)) for a,b,*pts in events]
off=center_mark([(854,269,1066,468),(711,509,1209,660),(636,722,1284,780)])
result=[]
for f in range(22*fps):
    t=f/fps
    a,b,line=max((x for x in tracks if x[0]<=t),default=tracks[0],key=lambda x:x[0])
    u=float(sweep(t,b,b-a,attack=.45))
    x,y=line.at(u*line.length)
    swap=exchange(t,(1.31,1.64,1.99),290,363,clearance=48)
    values=sweep(t,[.90+i*.019 for i in range(40)],.5,attack=.33)
    result.append([round(x,2),round(y,2),round(u,4),round(swap.width,3),int(swap.new),*[round(float(v),3) for v in values]])
Path('motion.json').write_text(json.dumps(dict(frames=result,offset=off),separators=(',',':')),'utf8')
