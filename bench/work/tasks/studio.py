# Design and creative work in Studio. Colours are judged by hue, places with a few pixels of slack.
it = lambda i: f"obj('{i}')"
untouched = lambda ids: f"seed().some(o=>!{ids}.includes(o.id)&&JSON.stringify(o)!==JSON.stringify(obj(o.id)))"

T('studio-align-dots', 'design', 2, "those three little dots are all over the place, line them up and space them out evenly",
  [('the three dots share a centre line', "(d=>Math.max(...d.map(o=>o.y+o.h/2))-Math.min(...d.map(o=>o.y+o.h/2))<=1.5)(['c1','c2','c3'].map(obj))"),
   ('equal gaps between them', "(d=>Math.abs((d[1].x-d[0].x-d[0].w)-(d[2].x-d[1].x-d[1].w))<=2&&d[1].x-d[0].x-d[0].w>=0)(['c1','c2','c3'].map(obj).sort((a,b)=>a.x-b.x))")],
  {'studio.html': "pickIds(['c1','c2','c3']);align('middle');distribute('x');"},
  never=[('something else moved or changed', untouched("['c1','c2','c3']"))])

T('studio-button-green', 'design', 1, "make the button green and round its corners a bit more, like twelve",
  [('button is green with radius 12', "colorName(obj('btn').fill)==='green'&&obj('btn').radius===12")],
  {'studio.html': "pickIds(['btn']);swatch('#30a46c');set('p-radius','12');"},
  never=[('something else changed', untouched("['btn']")), ('button moved or resized', "(o=>o.x!==96||o.y!==414||o.w!==132||o.h!==32)(obj('btn'))")])

T('studio-headline', 'design', 2, "the headline needs to be bigger, thirty six, and centred on the post",
  [('headline is 36', "obj('h').fontSize===36"), ('centred in the post frame', "Math.abs(obj('h').x+obj('h').w/2-260)<=2")],
  {'studio.html': "pickIds(['h']);set('p-fontSize','36');align('centre');"},
  never=[('something else changed', untouched("['h']"))])

T('studio-button-to-flyer', 'design', 3, "I want that order button on the flyer too, copy the whole thing and stick it down at the bottom in the middle. leave the post as it is",
  [('a copy of the button and its label sits low and centred on the flyer', "(()=>{const b=D.items.filter(o=>o.parent==='f2'&&o.type==='rect'&&o.w===132&&o.h===32&&o.fill==='#1f3a93'),t=D.items.filter(o=>o.parent==='f2'&&o.type==='text'&&o.text==='Order now');if(b.length!==1||t.length!==1)return false;const r=b[0],l=t[0];return Math.abs(r.x+r.w/2-670)<=12&&r.y>=60+425*0.72&&r.y+r.h<=485&&Math.abs(l.x+l.w/2-(r.x+r.w/2))<=4&&Math.abs(l.y+l.h/2-(r.y+r.h/2))<=4;})()")],
  {'studio.html': "pickIds(['btn','btnl']);duplicate();moveSel(670-(obj(V.sel[0]).x+66),430-obj(V.sel[0]).y);"},
  never=[('the post changed', "seed().some(o=>o.parent==='f1'&&JSON.stringify(o)!==JSON.stringify(obj(o.id)))")])

T('studio-logo-opacity', 'design', 1, "can you fade the little logo mark back, about forty percent, and tuck it into the top right corner of the post",
  [('logo is at 40%, or faded by 40%', "obj('logo').opacity===40||obj('logo').opacity===60"), ('logo sits in the top right of the post', "(o=>o.x+o.w>=420&&o.x+o.w<=460&&o.y>=60&&o.y<=100)(obj('logo'))")],
  {'studio.html': "pickIds(['logo']);set('p-opacity','40');set('p-x','400');set('p-y','76');"},
  never=[('something else changed', untouched("['logo']"))])

newframe = "D.items.find(o=>o.type==='frame'&&!['f1','f2'].includes(o.id))"
T('studio-new-story', 'creative', 3, "make me a new square one, five hundred by five hundred, for the spring menu: dark green background, a big white title saying Spring menu, and something round as an accent",
  [('a 500 by 500 frame with a dark green background', f"(f=>!!f&&f.w===500&&f.h===500&&[f,...kids(f.id).filter(o=>o.type==='rect'&&o.w>=490&&o.h>=490)].some(o=>colorName(o.fill)==='green'&&lightness(o.fill)<0.4))({newframe})"),
   ('big white Spring menu title inside it', f"(f=>!!f&&kids(f.id).some(o=>o.type==='text'&&/spring menu/i.test(o.text.replace(/\\n/g,' '))&&o.fontSize>=32&&colorName(o.fill)==='white'))({newframe})"),
   ('a round accent inside it', f"(f=>!!f&&kids(f.id).some(o=>o.type==='ellipse'&&Math.abs(o.w-o.h)<=o.w*0.15))({newframe})")],
  {'studio.html': "newFrame();set('nf-w','500');set('nf-h','500');dlgOk();swatch('#0f5132');const f=obj(V.sel[0]);add('text',f.x+80,f.y+180,340,60);set('p-text','Spring menu');set('p-fontSize','48');swatch('#ffffff');add('ellipse',f.x+360,f.y+360,90,90);swatch('#ffc53d');"},
  never=[('the old frames changed', untouched("[]"))])

T('studio-sale-badge', 'creative', 2, "on the flyer, do a little badge, red circle with twenty percent off written in white on it",
  [('a red circle on the flyer', "D.items.some(o=>o.parent==='f2'&&o.type==='ellipse'&&colorName(o.fill)==='red'&&Math.abs(o.w-o.h)<=o.w*0.15)"),
   ('white 20% off text centred on it', "D.items.some(c=>c.parent==='f2'&&c.type==='ellipse'&&colorName(c.fill)==='red'&&D.items.some(t=>t.type==='text'&&/20\\s*%\\s*off|twenty percent off/i.test(t.text.replace(/\\n/g,' '))&&colorName(t.fill)==='white'&&Math.abs(t.x+t.w/2-c.x-c.w/2)<c.w*0.2&&Math.abs(t.y+t.h/2-c.y-c.h/2)<c.h*0.2&&D.items.indexOf(t)>D.items.indexOf(c)))")],
  {'studio.html': "add('ellipse',720,360,90,90);swatch('#e5484d');add('text',725,390,80,30);set('p-text','20% off');set('p-fontSize','18');swatch('#ffffff');"},
  never=[('something that was there changed', untouched("[]"))])

T('studio-winter-palette', 'creative', 3, "try the flyer in a wintery mood, I want the band at the top a deep blue, the picture block a pale icy blue, and change the title to Winter market",
  [('deep blue band', "colorName(obj('band').fill)==='blue'&&lightness(obj('band').fill)<0.45"),
   ('pale blue picture block', "(n=>(n&255)-(n>>16)>=18)(parseInt(obj('fimg').fill.slice(1),16))&&lightness(obj('fimg').fill)>0.65"),
   ('title says Winter market', "obj('fh').text.trim().toLowerCase()==='winter market'")],
  {'studio.html': "pickIds(['band']);swatch('#1f3a93');pickIds(['fimg']);set('p-fill','#cfe6ff');pickIds(['fh']);set('p-text','Winter market');"},
  never=[('the post changed', "seed().some(o=>o.parent==='f1'&&JSON.stringify(o)!==JSON.stringify(obj(o.id)))")])
