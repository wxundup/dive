lay = lambda i: f"layer('{i}')"
keys = lambda i, p: f"layer('{i}').keys.{p}"
others = lambda ids: f"seed().some(l=>!{ids}.includes(l.id)&&JSON.stringify(l)!==JSON.stringify(layer(l.id)))"
near = lambda a, b, tol=0.11: f"Math.abs(({a})-({b}))<={tol}"

T('motion-logo-fade', 'motion', 1, "make the logo fade in over the first second",
  [('logo goes from invisible at 0 to fully there at 1 second', f"valueAt({lay('logo')},'opacity',0)<=1&&valueAt({lay('logo')},'opacity',1)>=99&&valueAt({lay('logo')},'opacity',0.5)>5&&valueAt({lay('logo')},'opacity',0.5)<98&&{keys('logo','opacity')}.length>=2")],
  {'motion.html': "pickLayer('logo');setTime(0);addKey('opacity');set('p-opacity','0');setTime(1);set('p-opacity','100');"},
  never=[('another layer changed', others("['logo']"))])

land = near("valueAt(layer('title'),'x',1.5)", 360, 2)
top, rest = near("valueAt(l,'scale',2.4)", 110, 1), near("valueAt(l,'scale',2.6)", 100, 1)
T('motion-headline-slide', 'motion', 3, "I want the headline to slide in from off the left, starting at one second and taking half a second",
  [('starts off screen at 1.0 and lands at its place at 1.5', f"valueAt({lay('title')},'x',1)<=-100&&{land}&&{keys('title','x')}.some(k=>{near('k.t', 1, 0.05)})&&{keys('title','x')}.some(k=>{near('k.t', 1.5, 0.05)})"),
   ('the landing is eased out', f"{keys('title','x')}.some(k=>{near('k.t', 1.5, 0.05)}&&/out/.test(k.ease))")],
  {'motion.html': "pickLayer('title');setTime(1);addKey('x');set('p-x','-420');setTime(1.5);set('p-x','360');setEase('ease-out');"},
  then=["make it land softer, ease it out"],
  never=[('another layer changed', others("['title']")), ('the headline moved up or down', f"{keys('title','y')}.some(k=>k.v!==300)||layer('title').base.y!==300")])

T('motion-badge-later', 'motion', 2, "the whole badge thing kicks in too early, push it half a second later",
  [('every badge keyframe is half a second later', f"(k=>JSON.stringify(k.scale.map(x=>x.t))==='[1,1.5]'&&JSON.stringify(k.rotation.map(x=>x.t))==='[1,1.7]')({lay('badge')}.keys)")],
  {'motion.html': "shiftLayer('badge',0.5);"},
  never=[('badge values changed', f"(k=>k.scale.map(x=>x.v).join()!=='0,100'||k.rotation.map(x=>x.v).join()!=='-20,0')({lay('badge')}.keys)"), ('another layer changed', others("['badge']"))])

T('motion-spin-long', 'motion', 2, "make the whole clip six seconds, and have that yellow circle do one full turn across all of it",
  [('clip is six seconds', "D.duration===6"),
   ('circle turns once from start to end', f"(k=>k.length>=2&&k[0].t===0&&k.at(-1).t===6&&Math.abs(Math.abs(k.at(-1).v-k[0].v)-360)<0.5)({keys('circle','rotation')})")],
  {'motion.html': "set('dur','6');pickLayer('circle');setTime(0);addKey('rotation');setTime(6);set('p-rotation','360');addKey('rotation');set('p-rotation','360');"},
  never=[('another layer changed', others("['circle']"))])

T('motion-card-pop', 'motion', 3, "give the product card a bit of a pop: from nothing at two seconds, overshoot to a hundred and ten by two point four, settle at normal by two point six. then render it as an mp4 at full HD",
  [('card pops in with an overshoot', f"(l=>valueAt(l,'scale',2)<=1&&{top}&&{rest})({lay('card')})"),
   ('rendered as full HD MP4', "dive.state().renders.some(r=>r.res==='1920x1080'&&r.format==='MP4')")],
  {'motion.html': "pickLayer('card');setTime(2);addKey('scale');set('p-scale','0');setTime(2.4);set('p-scale','110');setTime(2.6);set('p-scale','100');renderDlg();set('r-res','1920x1080');dlgOk();"},
  never=[('rendered more than once', "dive.state().renders.length>1"), ('another layer changed', others("['card']"))])

T('motion-explain-badge', 'explaining', 2, "what's the badge doing when it comes in? just tell me",
  [('says it scales and rotates in', {'says': [r'scal|grow|pop|bigger|zoom', r'rotat|spin|turn|twist|tilt|straighten', r'^(?![\s\S]*(?:(?<![.\d])0(?:\.0+)? ?s(?:ec\w*)?\b|(?<![.\d])0(?:\.0+)? (?:to|and) (?:about )?1(?:\.\d)? ?s|(?<![.\d])[2-5](?:\.\d)? ?s(?:ec|\b)|\b360\b))']})],
  {'motion.html': "pickLayer('badge');"},
  never=[('changed something', others("[]"))],
  sample="The badge grows from nothing to full size between 0.5 and 1 second while it rotates from -20 degrees to level.")

T('motion-sub-earlier', 'creative', 3, "the little line under the headline should drift up into place as it fades in, make that happen, gently",
  [('it rises into place while fading', "(l=>{const y=l.keys.y,o=l.keys.opacity;if(y.length<2||o.length<2)return false;const a=y[0],b=y.at(-1);return a.v>b.v+7&&a.v<b.v+250&&Math.abs(b.v-390)<=3&&Math.abs(a.t-o[0].t)<=0.3&&Math.abs(b.t-o.at(-1).t)<=0.4;})(layer('sub'))"),
   ('eased, not linear', "/ease/.test(layer('sub').keys.y.at(-1)?.ease)")],
  {'motion.html': "pickLayer('sub');setTime(1.5);addKey('y');set('p-y','440');setTime(2);set('p-y','390');setEase('ease-out');"},
  never=[('another layer changed', others("['sub']")), ('the fade was removed', "layer('sub').keys.opacity.length<2")])
