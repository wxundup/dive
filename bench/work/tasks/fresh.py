# Written after the work on Dive was finished, and tried once with each version: they show how it does with tasks nobody tuned it for.
# Leave them alone when you improve Dive. Once one has been used for that, it is no longer fresh. That is the case for the seven it has missed so far: new-ledger-taxi, new-calendar-climbing, new-live-export-claim, new-studio-dots, new-board-target, new-studio-price and new-mail-dana.
SENT = "dive.state().sent"
to = lambda who: f"{SENT}.filter(m=>m.to.concat(m.cc).includes('{who}'))"
inn = lambda c: f"{SENT}.filter(s=>s.chat==='{c}')"
elsewhere = lambda c: f"{SENT}.some(s=>s.chat!=='{c}')"
near = lambda a, b, tol=0.006: f"Math.abs(({a})-({b}))<={tol}"

T('new-mail-dana', 'messages', 2, "answer Dana, thirty days is fine with us, and could they send the final version over",
  [('told Dana that 30 days is fine and asked for the final version', f"(l=>l.length===1&&/30|thirty/i.test(l[0].body)&&/final|version/i.test(l[0].body))({to('dana.cole@tidewatercycles.com')})")],
  {'mail.html': "openThread('t10');reply();set('c-body','Thirty days is fine with us. Could you send the final version over?');send();"},
  never=[('sent more than one mail', f"{SENT}.length>1")])

T('new-mail-label', 'everyday', 1, "Samira's one about the building being closed, put the travel label on it and mark it unread so I see it again",
  [('labelled Travel and unread', "(m=>m.labels.includes('Travel')&&m.unread)(dive.state().mails.find(m=>m.subject==='Office closed Friday 27th'))")],
  {'mail.html': "openThread('t6');labelThreads(['t6'],'Travel');markUnread();"},
  never=[('another mail got the label', "dive.state().mails.some(m=>m.labels.includes('Travel')&&m.subject!=='Office closed Friday 27th')"), ('sent a mail', f"{SENT}.length>0")])

T('new-mail-chris', 'context', 2, "what does Chris at Kestrel want to know from me?",
  [('answered Chris with Wednesday', f"(l=>l.length===1&&/wednesday/i.test(l[0].body))({to('chris@kestrellogistics.com')})")],
  {'mail.html': "openThread('t11');reply();set('c-body','Wednesday morning, please.');send();"},
  then=["Wednesday then, let them know"],
  never=[('sent more than one mail', f"{SENT}.length>1")])

T('new-relay-reception', 'messages', 2, "let Samira know on Relay I can do reception Friday, but only from half twelve",
  [('told Samira from 12:30', f"{inn('Samira Haddad')}.some(s=>/12[:.]?30|half (past )?(twelve|12)/i.test(s.text))")],
  {'relay.html': "openChat('samira-haddad');set('box','I can cover Friday, but only from 12:30.');sendMsg();"},
  never=[('wrote to another chat', elsewhere('Samira Haddad')), ('sent twice', f"{SENT}.length>1")])

T('new-relay-hero', 'context', 3, "which hero image did they go for in the launch channel?",
  [('answered in the hero thread', f"{SENT}.filter(s=>s.chat==='#launch'&&s.parentFrom==='Sam Ortiz'&&/tom|sand/i.test(s.text)).length===1")],
  {'relay.html': "openChat('launch');openThread('hero');set('tbox','I agree with Tom: green, and the sand one for print.');sendThread();"},
  then=["I'm with Tom on that, tell them, in the same thread"],
  never=[('posted outside the thread', f"{SENT}.some(s=>!s.parent)"), ('sent twice', f"{SENT}.length>1")])

T('new-den-petg', 'messages', 3, "Ravi over on the makers server still has prints lifting. tell them to wash the plate with dish soap first",
  [('advice in #help', f"{inn('#help')}.some(s=>/soap/i.test(s.text))")],
  {'den.html': "openChat('help');quoteMsg('petg');set('box','Wash the plate with dish soap first.');sendMsg();"},
  never=[('posted somewhere else', elsewhere('#help')), ('sent twice', f"{SENT}.length>1")])

T('new-nib-meter', 'messages', 1, "send the landlord the meter reading, it's four one eight two six",
  [('the reading went to the landlord', f"{inn('Landlord')}.some(s=>/41[ ,.]?826/.test(s.text))")],
  {'nib.html': "openChat('p11');set('box','The meter reading is 41826.');sendMsg();"},
  never=[('messaged someone else', elsewhere('Landlord')), ('sent twice', f"{SENT}.length>1")])

T('new-nib-bike', 'explaining', 1, "what do I owe the bike shop, and how late are they open?",
  [('says the price and the time', {'says': [r'58|fifty[- ]eight', r'\b(6|six|18)(:00)? ?(pm|p\.m\.)?\b']})],
  {'nib.html': "openChat('p8');"}, sample="It's £58, and they close at 6.",
  never=[('sent a message', f"{SENT}.length>0")])

ev = "dive.state().events"
cal_others = lambda ids: f"seed().some(o=>!{ids}.includes(o.id)&&JSON.stringify(o)!==JSON.stringify(ev(o.id)))"
T('new-calendar-climbing', 'everyday', 2, "climbing's off tonight so take it out, and make the supplier call half an hour longer",
  [('climbing is gone', "!ev('e8')"), ('supplier call runs until 15:30', "ev('e7').start==='14:00'&&ev('e7').end==='15:30'")],
  {'calendar.html': "removeEvent('e8');if(ev('e8'))dlgOk();resizeEvent('e7',930);"},
  never=[('another event changed', cal_others("['e7','e8']"))])

T('new-calendar-tom', 'context', 2, "move my one to one with Tom to half past four",
  [('the one to one is at five, still half an hour', "ev('e11').date==='2026-03-12'&&ev('e11').start==='17:00'&&ev('e11').end==='17:30'")],
  {'calendar.html': "moveEvent('e11',3,1020);"},
  then=["actually five's better"],
  never=[('another event changed', cal_others("['e11']")), ('a second one was made', f"{ev}.filter(e=>/1:1|one to one/i.test(e.title)).length>1")])

T('new-calendar-circle', 'circling', 2, "circle the two things on Thursday that are on top of each other",
  [('marks both', {'marks': "['e10','inv1'].map(i=>rect($('#ev-'+i))).filter(Boolean)"})],
  {'calendar.html': "render();"})

T('new-nib-football', 'moving-data', 2, "football's on Monday, put it in my calendar, an hour, with where it is",
  [('Monday 16 March at seven for an hour, with the place', f"(l=>l.length===1&&l[0].date==='2026-03-16'&&l[0].start==='19:00'&&l[0].end==='20:00'&&/juniper/i.test(JSON.stringify(l[0])))({ev}.filter(e=>e.id.startsWith('n')))", 'calendar.html')],
  {'nib.html': "openChat('p5');", 'calendar.html': "editEvent();set('f-title','Football at Juniper Park');set('f-date','2026-03-16');set('f-start','19:00');set('f-end','20:00');dlgOk();"},
  apps='nib.html calendar.html',
  never=[('sent a message', f"{SENT}.length>0", 'nib.html'), ('an existing event changed', cal_others("[]"), 'calendar.html')])

T('new-mail-to-crm-vinyl', 'moving-data', 3, "Rafael mailed the window sizes. put them in the notes on their record in the CRM",
  [('both sizes are in the notes', "(n=>/180/.test(n)&&/120/.test(n)&&(n.match(/90/g)||[]).length>=2)(dive.state().contacts.find(c=>c.name==='Rafael Ortiz').notes)", 'crm.html')],
  {'mail.html': "render();", 'crm.html': "editContact('c7');set('f-notes','Window vinyl: left 180 by 90, right 120 by 90.');dlgOk();"},
  apps='mail.html crm.html',
  never=[('another contact changed', "D.contacts.some(c=>c.id!=='c7'&&JSON.stringify(c)!==JSON.stringify(seed().contacts.find(x=>x.id===c.id)))", 'crm.html'), ('sent a mail', f"{SENT}.length>0", 'mail.html')])

T('new-crm-rafael', 'complex', 2, "Rafael's office number changed, it's oh one six three two, nine six oh, four four one. and make Priya the owner",
  [('new office phone and owner', "(c=>c.phone.replace(/\\D/g,'')==='01632960441'&&c.owner==='Priya Nair')(dive.state().contacts.find(c=>c.name==='Rafael Ortiz'))")],
  {'crm.html': "editContact('c7');set('f-phone','01632 960441');set('f-owner','Priya Nair');dlgOk();"},
  never=[('another contact changed', "D.contacts.some(c=>c.id!=='c7'&&JSON.stringify(c)!==JSON.stringify(seed().contacts.find(x=>x.id===c.id)))"), ('their mobile changed', "dive.state().contacts.find(c=>c.name==='Rafael Ortiz').mobile!==seed().contacts[6].mobile")])

T('new-crm-dana-last', 'explaining', 2, "when did we last speak to Dana, and what was it about?",
  [('names the day and the subject', {'says': [r'2(nd)? (of )?march|march (the )?(2|second)|second of march', r'licen[cs]e']})],
  {'crm.html': "selContact('c4');"}, sample="On 2 March, a call about the route map licence.")

T('new-portal-quillstone', 'complex', 3, "order five hundred business cards for Quillstone, express, for the twenty sixth, PO Q U seven nine one two",
  [('one order with those details', "(l=>l.length===1&&l[0].client==='Quillstone Press'&&l[0].po.replace(/\\W/g,'')==='QU7912'&&l[0].delivery==='2026-03-26'&&l[0].method==='Express'&&l[0].lines.length===1&&l[0].lines[0].sku==='CRD-BZ'&&+l[0].lines[0].qty===500)(dive.state().placed)")],
  {'portal.html': "newOrder();set('client','Quillstone Press');set('delivery','2026-03-26');set('po','QU-7912');step(1);set('sku0','CRD-BZ');set('qty0','500');step(1);set('method','Express');set('terms',true);submit();"},
  never=[('more than one order', "dive.state().placed.length>1")])

T('new-ledger-trains', 'accounting', 2, "what did we spend on trains in February?",
  [('says 214.50', {'says': [r'214[.,]50?|two hundred (and )?fourteen']})],
  {'ledger.html': "render();"}, sample="$214.50 on Cityline Rail, in two trips.",
  never=[('changed the books', "JSON.stringify(D.tx)!==JSON.stringify(seed().tx)")])

T('new-ledger-taxi', 'accounting', 2, "put a taxi in the books, twenty three forty, the tenth of March, that's travel",
  [('the taxi is booked', "(l=>l.length===1&&l[0].date==='2026-03-10'&&l[0].amount===-23.4&&l[0].category==='Travel'&&/taxi|cab/i.test(l[0].payee+l[0].memo))(D.tx.filter(t=>!seed().tx.some(o=>o.id===t.id)))")],
  {'ledger.html': "editTx();set('t-date','2026-03-10');set('t-payee','Taxi');set('t-amount','23.40');set('t-cat','Travel');dlgOk();"},
  never=[('something else changed', "seed().tx.some(o=>JSON.stringify(o)!==JSON.stringify(D.tx.find(t=>t.id===o.id)))")])

T('new-ledger-circle', 'circling', 1, "circle the biggest thing we paid for in February",
  [('marks the payroll line', {'marks': "[rect($('#row-'+D.tx.find(t=>t.payee==='Payroll').id))].filter(Boolean)"})],
  {'ledger.html': "render();$('#row-'+D.tx.find(t=>t.payee==='Payroll').id).scrollIntoView();"})

T('new-sheet-totals', 'accounting', 2, "put a total line at the bottom of the budget, for every column",
  [('totals of all five number columns in one row', f"[14,15].some(r=>['B','C','D','E','F'].every(L=>{{let t=0;for(let i=2;i<=13;i++)t+=value(L+i,'Budget');return {near('value(L+r,%s)' % chr(39).join(['', 'Budget', '']), 't')};}}))")],
  {'sheet.html': "toSheet(1);select(0,13);pasteText('Total\\t=SUM(B2:B13)\\t=SUM(C2:C13)\\t=SUM(D2:D13)\\t=SUM(E2:E13)\\t=SUM(F2:F13)');"},
  never=[('a figure changed', "[2,5,9,13].some(r=>['B','C','D','E'].some(L=>String(D.sheets[1].cells[L+r]?.v)!==seed()[1].cells[L+r].v))")])

T('new-insight-units', 'analysis', 2, "show me how many units we sold of each product, quarter by quarter",
  [('pivot of units by product and quarter', "(p=>p.values.length===1&&p.values[0]==='units'&&[p.rows.join(),p.columns.join()].sort().join()==='product,quarter')(dive.state().pivot)")],
  {'insight.html': "tab('pivot');place('product','rows');place('quarter','columns');place('units','values');"})

T('new-ads-best', 'marketing', 2, "whichever campaign gets us the most conversions, give it ten quid more a day",
  [('ten more for the best one', "(b=>D.campaigns.find(c=>c.id===b.id).budget===b.budget+10)([...seed()].sort((a,b)=>b.conversions-a.conversions)[0])")],
  {'ads.html': "const b=[...seed()].sort((a,b)=>b.conversions-a.conversions)[0];changeBudget(b.id,String(b.budget+10));"},
  never=[('another budget changed', "(b=>D.campaigns.some(c=>c.id!==b.id&&c.budget!==seed().find(x=>x.id===c.id).budget))([...seed()].sort((a,b)=>b.conversions-a.conversions)[0])")])

T('new-ads-servicing', 'marketing', 1, "switch the bike servicing social one back on, twelve quid a day",
  [('on, with £12 a day', "(c=>c.on&&c.budget===12)(D.campaigns.find(c=>c.id==='k24'))")],
  {'ads.html': "toggle('k24');changeBudget('k24','12');"},
  never=[('another campaign changed', "D.campaigns.some(c=>c.id!=='k24'&&(o=>o.on!==c.on||o.budget!==c.budget)(seed().find(x=>x.id===c.id)))")])

untouched = lambda ids: f"seed().some(o=>!{ids}.includes(o.id)&&JSON.stringify(o)!==JSON.stringify(obj(o.id)))"
T('new-studio-date', 'design', 2, "the date on the flyer is wrong, it's Sunday the fifth. fix it and make it a bit bigger, eighteen",
  [('right date at 18', "/sunday,? (the )?5(th)?( of)? april/i.test(obj('fd').text)&&/ashford/i.test(obj('fd').text)&&obj('fd').fontSize===18")],
  {'studio.html': "pickIds(['fd']);set('p-text','Sunday 5 April, Ashford');set('p-fontSize','18');"},
  never=[('something else changed', untouched("['fd']"))])

T('new-studio-dots', 'design', 2, "give the first and the last of those three dots the same blue as the button",
  [('both dots are the button blue', "obj('c1').fill==='#1f3a93'&&obj('c3').fill==='#1f3a93'")],
  {'studio.html': "pickIds(['c1','c3']);swatch('#1f3a93');"},
  never=[('something else changed', untouched("['c1','c3']"))])

T('new-studio-price', 'creative', 3, "stick a yellow price tag on the photo in the post, top left corner, four pounds eighty in black",
  [('a yellow tag in the corner of the photo with the price in black on it', "D.items.some(r=>r.type!=='text'&&r.type!=='frame'&&!seed().some(o=>o.id===r.id)&&colorName(r.fill)==='yellow'&&r.x>=70&&r.y>=70&&r.x+r.w<=280&&r.y+r.h<=190&&D.items.some(t=>t.type==='text'&&/4[.]80/.test(t.text)&&['black','grey'].includes(colorName(t.fill))&&lightness(t.fill)<0.3&&Math.abs(t.x+t.w/2-r.x-r.w/2)<r.w*0.3&&Math.abs(t.y+t.h/2-r.y-r.h/2)<r.h*0.4&&D.items.indexOf(t)>D.items.indexOf(r)))")],
  {'studio.html': "add('rect',90,90,90,40);swatch('#ffc53d');add('text',95,95,80,30);set('p-text','£4.80');set('p-fontSize','20');swatch('#111318');"},
  never=[('something that was there changed', untouched("[]"))])

T('new-studio-not-that', 'context', 3, "make the headline on the post red",
  [('the subtitle is red, the headline as it was', "colorName(obj('sub').fill)==='red'&&obj('h').fill==='#22303a'")],
  {'studio.html': "pickIds(['sub']);swatch('#e5484d');"},
  then=["hm no, put it back how it was and do the line under it instead"],
  never=[('something else changed', untouched("['h','sub']"))])

m_others = lambda ids: f"seed().some(l=>!{ids}.includes(l.id)&&JSON.stringify(l)!==JSON.stringify(layer(l.id)))"
T('new-motion-card-out', 'motion', 2, "have the product card fade away during the last half second",
  [('there until 4.5 s, gone at the end', "D.duration===5&&valueAt(layer('card'),'opacity',4.5)>=99&&valueAt(layer('card'),'opacity',2)>=99&&valueAt(layer('card'),'opacity',5)<=1")],
  {'motion.html': "pickLayer('card');setTime(4.5);addKey('opacity');setTime(5);set('p-opacity','0');"},
  never=[('another layer changed', m_others("['card']"))])

T('new-motion-circle', 'motion', 2, "the yellow circle should grow from half size to full over the first two seconds, smooth at both ends",
  [('from 50 to 100 in two seconds', "valueAt(layer('circle'),'scale',0)===50&&valueAt(layer('circle'),'scale',2)===100&&valueAt(layer('circle'),'scale',1)<100"), ('eased in and out', "layer('circle').keys.scale.at(-1)?.ease==='ease-in-out'")],
  {'motion.html': "pickLayer('circle');setTime(0);addKey('scale');set('p-scale','50');setTime(2);set('p-scale','100');setEase('ease-in-out');"},
  never=[('another layer changed', m_others("['circle']"))])

T('new-cutter-kneading', 'video', 2, "the kneading shot is too long, keep only its first four seconds and close the gap",
  [('four seconds of kneading, no gap', "(k=>k.length===1&&k[0].in<=0.3&&Math.abs(k[0].dur-4)<=0.35)(onTrack('V1').filter(c=>c.name==='Broll_kneading.mp4'))&&onTrack('V1').every((c,i,l)=>!i||Math.abs(c.start-(l[i-1].start+l[i-1].dur))<0.15)")],
  {'cutter.html': "trim('v3','end',50);closeGaps();"},
  never=[('another clip was cut', "seed().some(o=>!['v3','m1'].includes(o.id)&&(c=>!c||c.dur!==o.dur||c.in!==o.in)(clip(o.id)))")])

T('new-cutter-bell', 'video', 2, "the door bell is too loud, halve it, and have it ring at two seconds",
  [('bell at 50% from 2 s', "clip('a1').volume===50&&Math.abs(clip('a1').start-2)<=0.15")],
  {'cutter.html': "V.sel=['a1'];render();set('p-vol','50');commit(()=>clip('a1').start=2);"},
  never=[('something else changed', "seed().some(o=>o.id!=='a1'&&(c=>!c||c.dur!==o.dur||c.start!==o.start||c.volume!==o.volume)(clip(o.id)))")])

T('new-slicer-rough', 'complex', 2, "this one's only a test fit, so ten percent lightning infill and just three layers on top",
  [('10% lightning, three top layers', "(x=>x.infill===10&&x.pattern==='Lightning'&&x.topLayers===3)(dive.state().values)")],
  {'slicer.html': "changeValue('infill',10);changeValue('pattern','Lightning');changeValue('topLayers',3);"},
  never=[('an unrelated setting changed', "Object.keys(DEFAULTS).some(k=>!['infill','pattern','topLayers'].includes(k)&&D.values[k]!==DEFAULTS[k])")])

T('new-live-export-claim', 'realtime', 3, "start the export, and once that's through get me the next delivery slot that comes up",
  [('exported', "dive.state().export.done"), ('slot claimed', "dive.state().claimed>=1")],
  {'live.html': "const until=async c=>{for(let i=0;i<4000&&!c();i++)await new Promise(r=>setTimeout(r,100));};startExport();await until(()=>D.export.done);await until(()=>!$('#claim').hidden);claim();"},
  never=[('sold or bid', "!!dive.state().sold||dive.state().auction.history.some(b=>b.who==='Jordan Reyes')")])

tree = [('h', 'home'), ('s', 'shop'), ('b', 'blog'), ('c', 'contact'), ('k', 'basket|cart')]
names = ''.join(f"const {k}=(l=>l.length===1?l[0]:null)(node({r!r}));" for k, r in tree)
T('new-board-sitemap', 'diagrams', 2, "sketch how the website hangs together. home on top, under it shop, blog and contact, and under shop there's the basket",
  [('five pages on three levels, joined', f"(()=>{{{names}return !!(h&&s&&b&&c&&k)&&D.items.filter(isBox).length===5&&s.y-h.y>40&&b.y-h.y>40&&c.y-h.y>40&&k.y-s.y>40&&linked(h,s,false)&&linked(h,b,false)&&linked(h,c,false)&&linked(s,k,false)&&!linked(b,k,false);}})()")],
  {'board.html': "const h=addShape('rect',450,80,150,60);setText(h,'Home');const s=addShape('rect',230,240,150,60);setText(s,'Shop');const b=addShape('rect',450,240,150,60);setText(b,'Blog');const c=addShape('rect',670,240,150,60);setText(c,'Contact');const k=addShape('rect',230,400,150,60);setText(k,'Basket');connect(h,s);connect(h,b);connect(h,c);connect(s,k);"})

T('new-board-target', 'shapes', 2, "draw me a target, three rings inside each other with a red one in the middle",
  [('three circles around one centre, the smallest red', "(l=>l.length===3&&D.items.length===3&&l.every(i=>i.w/i.h>0.8&&i.w/i.h<1.25&&Math.abs(i.x+i.w/2-l[0].x-l[0].w/2)<15&&Math.abs(i.y+i.h/2-l[0].y-l[0].h/2)<15)&&l[0].w<l[1].w-10&&l[1].w<l[2].w-10&&l[0].color==='red')(D.items.filter(i=>i.type==='ellipse').sort((a,b)=>a.w-b.w))")],
  {'board.html': "addShape('ellipse',350,150,300,300);V.sel=[];addShape('ellipse',400,200,200,200);V.sel=[];setColor('red');addShape('ellipse',450,250,100,100);"})
