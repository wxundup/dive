# Diagrams and shapes on the whiteboard: kind, number, relative place, labels and links, tolerant about exact spots.
def boxes(spec, y=250, dx=230, x=150, color=None):
    """JS that draws labelled rectangles in a row and names them n0, n1, ..."""
    return ''.join(f"const n{i}=addShape('rect',{x+i*dx},{y},150,70);setText(n{i},{t!r});" for i, t in enumerate(spec))

ONE = "(l=>l.length===1?l[0]:null)"
def nodes(*res):
    return ''.join(f"const {k}={ONE}(node({r!r}));" for k, r in res)
def js(res, cond):
    names = '&&'.join(k for k, _ in res)
    return f"(()=>{{{nodes(*res)}return !!({names}&&({cond}));}})()"
# a comes before b reading left to right or top to bottom
BEFORE = "((a,b)=>b.x-a.x>40||b.y-a.y>40)"
boxcount = "D.items.filter(isBox).length"
arrows = "D.items.filter(i=>i.type==='arrow')"

# a step about checking, printing or delivering "the order" is not the first step
flow = [('a', '^(?!.*(check|review|print|deliver)).*(order|customer|place)'), ('b', 'check'), ('c', 'print'), ('d', 'deliver')]
T('board-order-flow', 'diagrams', 2, "can you sketch how an order goes through us: the customer places it, we check it, it goes to print, then it gets delivered",
  [('four labelled steps', js(flow, f"{boxcount}===4")),
   ('joined in order', js(flow, f"linked(a,b)&&linked(b,c)&&linked(c,d)&&{arrows}.length===3")),
   ('reads in one direction', js(flow, f"{BEFORE}(a,b)&&{BEFORE}(b,c)&&{BEFORE}(c,d)"))],
  {'board.html': boxes(['Customer orders', 'We check it', 'Print', 'Delivery']) + "connect(n0,n1);connect(n1,n2);connect(n2,n3);"})

dec = [('q', 'approved|proof.*[?]|^proof ok'), ('p', '^(?!.*design).*print'), ('d', 'design|redo|revis')]
T('board-proof-decision', 'diagrams', 2, "draw a little flowchart, is the proof approved? if yes it goes to print, if not it goes back to design",
  [('a diamond asks about the proof', js(dec, "q.type==='diamond'")),
   ('both branches leave the diamond', js(dec, "linked(q,p)&&linked(q,d)")),
   ('branches are marked yes and no', js(dec, f"(t=>/yes|approved/i.test(t(p))&&/\\bno\\b|not/i.test(t(d)))(n=>{arrows}.filter(a=>a.from===q.id&&a.to===n.id).map(arrowText).join(' '))"))],
  {'board.html': "const q=addShape('diamond',420,120,190,100);setText(q,'Proof approved?');const p=addShape('rect',720,135,140,70);setText(p,'Print');const d=addShape('rect',445,340,140,70);setText(d,'Back to design');connect(q,p,'Yes');connect(q,d,'No');"})

org = [('p', 'priya'), ('s', 'ortiz|^sam'), ('t', 'tom'), ('n', 'noor')]
T('board-org-chart', 'diagrams', 2, "make me an org chart. Priya's at the top, Sam Ortiz and Tom both report to Priya, and Noor reports to Sam",
  [('four people', js(org, f"{boxcount}===4")),
   ('each under their manager', js(org, "s.y-p.y>40&&t.y-p.y>40&&n.y-s.y>40&&Math.abs(s.y-t.y)<80")),
   ('lines join the right people', js(org, f"linked(p,s,false)&&linked(p,t,false)&&linked(s,n,false)&&!linked(p,n,false)&&!linked(t,n,false)"))],
  {'board.html': "const p=addShape('rect',450,80,150,60);setText(p,'Priya');const s=addShape('rect',300,240,150,60);setText(s,'Sam Ortiz');const t=addShape('rect',600,240,150,60);setText(t,'Tom');const n=addShape('rect',300,400,150,60);setText(n,'Noor');connect(p,s);connect(p,t);connect(s,n);"})

cyc = [('a', 'plan'), ('b', 'build|make'), ('c', 'test')]
T('board-cycle', 'diagrams', 1, "draw a loop: plan, build, test, and then back round to plan again",
  [('three steps', js(cyc, f"{boxcount}===3")), ('arrows go round in a circle', js(cyc, f"linked(a,b)&&linked(b,c)&&linked(c,a)&&{arrows}.length===3"))],
  {'board.html': "const a=addShape('ellipse',430,90,150,80);setText(a,'Plan');const b=addShape('ellipse',650,380,150,80);setText(b,'Build');const c=addShape('ellipse',230,380,150,80);setText(c,'Test');connect(a,b);connect(b,c);connect(c,a);"})

def rect(i, x, y, w=150, h=70, text='', color='black', type='rect', filled=False):
    return {'id': i, 'type': type, 'x': x, 'y': y, 'w': w, 'h': h, 'color': color, 'filled': filled, 'text': text}
def arr(i, a, b):
    return {'id': i, 'type': 'arrow', 'x1': 0, 'y1': 0, 'x2': 0, 'y2': 0, 'from': a, 'to': b, 'color': 'black', 'text': ''}
pipe = {'items': [rect('a', 150, 250, text='Design'), rect('b', 420, 250, text='Build'), rect('c', 690, 250, text='Ship'), arr('e1', 'a', 'b'), arr('e2', 'b', 'c')], 'next': 10}
qa = [('a', '^design'), ('b', '^build'), ('q', '^qa|quality|test'), ('c', '^ship')]
T('board-insert-qa', 'diagrams', 3, "we're missing QA in this. it sits between build and ship, so hook it up properly",
  [('QA step sits between Build and Ship', js(qa, f"{boxcount}===4&&(q.x>b.x&&q.x<c.x||Math.abs(q.y-b.y)>50&&q.x>=b.x-20&&q.x<=c.x+20)")),
   ('rewired through QA', js(qa, f"linked(a,b)&&linked(b,q)&&linked(q,c)&&!linked(b,c)&&{arrows}.length===3"))],
  {'board.html': "V.sel=['e2'];del();move(['c'],200,0);const q=addShape('rect',690,250,150,70);setText(q,'QA');connect('b',q);connect(q,'c');"},
  start={'board.html': pipe})

ell = "D.items.filter(i=>i.type==='ellipse')"
rects = "D.items.filter(i=>i.type==='rect')"
round_ = "(i=>i.w/i.h>0.75&&i.w/i.h<1.33)"
apart = "(l=>l.every((a,n)=>l.slice(n+1).every(b=>a.x+a.w<=b.x+6||b.x+b.w<=a.x+6||a.y+a.h<=b.y+6||b.y+b.h<=a.y+6)))"
T('board-three-circles', 'shapes', 1, "just draw me three red circles in a row",
  [('three red circles side by side', f"(l=>l.length===3&&D.items.length===3&&l.every(i=>i.color==='red'&&{round_}(i))&&{apart}(l)&&Math.max(...l.map(i=>i.y+i.h/2))-Math.min(...l.map(i=>i.y+i.h/2))<40)({ell})")],
  {'board.html': "setColor('red');V.sel=[];[250,420,590].forEach(x=>{addShape('ellipse',x,250,100,100);V.sel=[];});"})

T('board-square-circle', 'shapes', 1, "put a blue square on there and a green circle to the right of it",
  [('a blue square with a green circle to its right', f"(r=>e=>r.length===1&&e.length===1&&D.items.length===2&&r[0].color==='blue'&&{round_}(r[0])&&e[0].color==='green'&&{round_}(e[0])&&e[0].x>=r[0].x+r[0].w-6&&Math.abs((e[0].y+e[0].h/2)-(r[0].y+r[0].h/2))<r[0].h)({rects})({ell})")],
  {'board.html': "setColor('blue');V.sel=[];addShape('rect',300,250,120,120);V.sel=[];setColor('green');addShape('ellipse',520,250,120,120);"})

T('board-traffic-light', 'shapes', 2, "draw a traffic light, you know, the box with the three lights in it, proper colours",
  [('one box with red, yellow and green circles inside, top to bottom', f"(r=>e=>r.length>=1&&e.length===3&&(s=>s[0].color==='red'&&['yellow','orange'].includes(s[1].color)&&s[2].color==='green'&&s.every({round_})&&r.some(b=>s.every(c=>inside(b,c.x+c.w/2,c.y+c.h/2)))&&{apart}(s))([...e].sort((a,b)=>a.y-b.y)))({rects})({ell})")], # a post under the box is welcome
  {'board.html': "addShape('rect',450,100,140,400);V.sel=[];['red','yellow','green'].forEach((c,i)=>{setColor(c);addShape('ellipse',470,120+i*125,100,100);V.sel=[];});"})

T('board-snowman', 'shapes', 2, "make a snowman out of circles, three of them, little one on top",
  [('three stacked circles growing downwards', f"(s=>s.length===3&&s.every({round_})&&s[0].w<s[1].w&&s[1].w<s[2].w&&s.every(c=>Math.abs((c.x+c.w/2)-(s[0].x+s[0].w/2))<30)&&s[1].y+s[1].h/2>s[0].y+s[0].h/2+s[0].h/3&&s[2].y+s[2].h/2>s[1].y+s[1].h/2+s[1].h/3&&s[1].y<=s[0].y+s[0].h+20&&s[2].y<=s[1].y+s[1].h+20)([...{ell}].sort((a,b)=>b.w-a.w).filter((c,i,a)=>i<3||c.w>a[2].w/3).sort((a,b)=>a.y-b.y))")], # eyes and buttons are welcome
  {'board.html': "addShape('ellipse',475,90,80,80);addShape('ellipse',455,168,120,120);addShape('ellipse',430,285,170,170);"})

mess = {'items': [rect('r1', 120, 120, 90, 90, color='red'), rect('r2', 320, 150, 100, 100, color='blue', type='ellipse'), rect('r3', 560, 120, 90, 90, color='red', type='diamond'),
                  rect('r4', 760, 160, 120, 80, color='green'), rect('r5', 260, 380, 80, 80, color='red', type='ellipse'), rect('box', 620, 370, 240, 180, color='black')], 'next': 10}
T('board-red-and-move', 'shapes', 3, "get rid of everything red, then put the blue circle inside the big black box",
  [('nothing red is left', "D.items.length===3&&!D.items.some(i=>i.color==='red')"),
   ('the blue circle is inside the black box', "(c=>b=>!!c&&!!b&&c.x>=b.x-4&&c.y>=b.y-4&&c.x+c.w<=b.x+b.w+4&&c.y+c.h<=b.y+b.h+4)(item('r2'))(item('box'))")],
  {'board.html': "V.sel=['r1','r3','r5'];del();move(['r2'],370,260);"},
  start={'board.html': mess},
  never=[('the box or the green shape changed', "(()=>{const g=item('r4'),b=item('box');return !g||!b||g.x!==760||g.y!==160||b.w!==240||b.h!==180;})()")])
