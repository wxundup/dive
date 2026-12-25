L, K, C, O, W = 'loft_b.html', 'kiln_b.html', 'cave_b.html', 'organ_b.html', 'warden_b.html'
j = __import__('json').dumps

# ---- loft
bid = lambda i: f"D.birds.find(b=>b.id==='{i}')"
birds_same = lambda ids, keys="['name','ring','sex','colour','sec','health','status']": f"seed().some(o=>!{j(ids)}.includes(o.id)&&{keys}.some(k=>{bid(chr(39)+'+o.id+'+chr(39)) if False else 'D.birds.find(b=>b.id===o.id)'}?.[k]!==o[k]))"
entries = lambda r: f"D.races.find(r=>r.id==='{r}').entries"
is_set = lambda arr, ids: f"[...{arr}].sort().join()==={j(','.join(sorted(ids)))}"
new_doses = "D.doses.filter(d=>!(d.bird==='b24'&&d.date==='2026-03-09'))"
dosed = lambda ids, rem, days: f"{j(ids)}.every(i=>{new_doses}.some(d=>d.bird===i&&d.remedy==='{rem}'&&d.days==={days}&&d.date==='2026-03-11'))"

fit = ['b1', 'b2', 'b4', 'b5', 'b6', 'b8', 'b10', 'b11']
T('odd-b-01', 'hidden', 3, "right so saturday... chuck the whole widowhood lot in the basket for it, apart from anyone who isn't right",
  [('the fit widowhood birds are in the Saturday race, without the one held back', is_set(entries('r1'), fit))],
  {L: "V.marked=['b1','b2','b3','b4','b5','b6','b8','b10','b11'];basketDlg();set('bk-r','r1');dlgOk();unbasket('r1|b3');"},
  then=["oh and take Old Gaffer back out actually, they're too old for that now"],
  never=[('basketed for the other race', entries('r2') + ".length>0"), ('birds struck off or moved', birds_same([]))])

T('odd-b-02', 'hidden', 2, "one of them's got a cold hasn't it, get them away from the others",
  [('the sneezing bird is in the hospital pen', bid('b9') + ".sec==='hosp'"),
   ('it has a five day course of respiratory powder', dosed(['b9'], 'Respiratory powder', 5))],
  {L: "moveDlg('b9');set('m-to','hosp');dlgOk();doseDlg('b9');set('d-rem','Respiratory powder');set('d-days','5');dlgOk();"},
  then=["and start them on the respiratory powder, five days"],
  never=[('another bird changed', birds_same(['b9'])), ('another bird was dosed', new_doses + ".some(d=>d.bird!=='b9')")])

young = ['b17', 'b18', 'b19', 'b20', 'b21', 'b22', 'b23']
T('odd-b-03', 'hidden', 2, "the young uns all had their worming today, every one of them, can you get that written down, it's just the one day",
  [('every young bird has a one day worming entry today', dosed(young, 'Worming capsule', 1))],
  {L: "V.marked=" + j(young) + ";doseDlg();set('d-rem','Worming capsule');set('d-days','1');dlgOk();"},
  never=[('a bird from another loft was entered', new_doses + f".some(d=>!{j(young)}.includes(d.bird))"), ('a young bird was entered twice', new_doses + ".length>7")])

T('odd-b-04', 'niche', 2, "I gave Old Gaffer and Pepperpot them worming capsules this morning, um, it's a three day thing, write that up",
  [('both have a three day worming entry today', dosed(['b2', 'b3'], 'Worming capsule', 3))],
  {L: "V.marked=['b2','b3'];doseDlg();set('d-rem','Worming capsule');set('d-days','3');dlgOk();"},
  never=[('another bird was entered', new_doses + ".some(d=>!['b2','b3'].includes(d.bird))"), ('entered twice', new_doses + ".length>2")])

T('odd-b-05', 'niche', 2, "Slate Queen never made it home off that race, gone, take them off the books",
  [('Slate Queen is struck off as lost', bid('b6') + ".status==='lost'")],
  {L: "strikeDlg('b6');set('s-why','Lost');dlgOk();"},
  never=[('another bird changed', birds_same(['b6']))])

T('odd-b-06', 'niche', 3, "put Copper Duke and Miss Ashby together, um, box four",
  [('Copper Duke and Miss Ashby are paired in box four', "D.pairs.some(p=>p.box===4&&p.cock==='b1'&&p.hen==='b12')"),
   ('box one is split up', "!D.pairs.some(p=>p.box===1)")],
  {L: "openPage('pairs');pairDlg(4);set('p-c','b1');set('p-h','b12');dlgOk();splitBox(1);dlgOk();"},
  then=["and split up the pair in box one, they're not getting on"],
  never=[('another pair made', "D.pairs.some(p=>![1,4].includes(p.box))"), ('birds struck off or moved', birds_same([]))])

T('odd-b-07', 'niche', 2, "Harbour Jack's wing has come right, mark them as fit again",
  [('Harbour Jack is marked fit', "/^(fit|fine|ok|okay|sound|healthy|recovered|)$/i.test(" + bid('b7') + ".health.trim())"),
   ('Harbour Jack is basketed for Kettle Cross', is_set(entries('r2'), ['b7']))],
  {L: "selBird('b7');openTab('Health');set('h-note','');saveHealth('b7');basketDlg('b7');set('bk-r','r2');dlgOk();"},
  then=["and put them in for the longer of the two races"],
  never=[('another bird changed', birds_same(['b7'])), ('basketed for the short race', entries('r1') + ".length>0")])

tansy = "D.birds.filter(b=>/tansy/i.test(b.name))"
T('odd-b-08', 'everyday', 2, "I've rung a new squeaker, ring number N B twenty six K four oh eight one seven, it's a blue bar hen, call them Tansy, they're going in with the young birds",
  [('Tansy is registered once with that ring, a young bird hen', f"(l=>l.length===1&&l[0].ring.replace(/\\s/g,'')==='NB26K40817'&&l[0].sex==='Hen'&&l[0].sec==='yb')({tansy})"),
   ('colour corrected to blue chequer', tansy + "[0]?.colour==='Blue chequer'")],
  {L: "ringDlg();set('n-ring','NB26 K 40817');set('n-name','Tansy');set('n-sex','Hen');set('n-col','Blue chequer');set('n-sec','yb');dlgOk();"},
  then=["sorry no, they're a blue chequer not a bar"],
  never=[('more than one new bird', "D.birds.length>25"), ('another bird changed', birds_same([]))])

T('odd-b-09', 'everyday', 1, "what's the ring number on the Admiral again",
  [('reads out the ring number', {'says': [r'58[ ,-]?003|five eight (oh|zero|double (oh|zero)) ?(oh |zero )?three']})],
  {L: ""},
  never=[('changed something', birds_same([])), ('struck a bird off', "D.birds.length!==24")],
  sample="The Admiral's ring is NB19 K 58003.")

# ---- kiln
progs_same = lambda ids: f"progs().some(o=>!{j(ids)}.includes(o.id)&&JSON.stringify(o.segs)!==JSON.stringify(prog(o.id).segs))"
segs = lambda i, want: f"JSON.stringify(prog('{i}').segs.map(s=>[s.rate,s.temp,s.soak]))==='{j(want, separators=(',', ':'))}'"

T('odd-b-10', 'niche', 3, "on the stoneware one, let it sit at the very top for fifteen minutes longer than it does now, and save that",
  [('stoneware top soak is 25 minutes and stored', segs('P3', [[150, 600, 0], [180, 1100, 0], [80, 1240, 25]]))],
  {K: "set('s3-soak','25');store();"},
  never=[('another programme changed', progs_same(['P3'])), ('a firing was armed', "!!D.armed")])

T('odd-b-11', 'niche', 3, "the decal programme, the second ramp is too quick, knock it down to eighty an hour and keep it",
  [('decal second segment is 80 an hour to 800, stored', segs('P5', [[100, 400, 15], [80, 800, 5]]))],
  {K: "selectProg('P5');set('s2-rate','80');set('s2-temp','800');store();"},
  then=["and have that bit go up to eight hundred instead of seven eighty"],
  never=[('another programme changed', progs_same(['P5'])), ('a firing was armed', "!!D.armed")])

T('odd-b-12', 'niche', 3, "I want the slow bisque to start itself at ten o'clock tonight",
  [('slow bisque armed with a six hour delay', "!!D.armed&&D.armed.prog==='P1'&&D.armed.delay===360"),
   ('vent fully open', "D.vent===4")],
  {K: "selectProg('P1');armDlg();set('a-h','6');set('a-m','0');dlgOk();commit(d=>d.vent=4);"},
  then=["and open the vent right up for it"],
  never=[('a programme was altered', progs_same([]))])

loaded = "D.pieces.filter(p=>p.load).map(p=>p.id)"
T('odd-b-13', 'hidden', 3, "can you get the next bisque load together, only the stuff that's actually dry enough to go in",
  [('exactly the bone dry greenware is in the load', is_set(loaded, ['w1', 'w3', 'w5', 'w7'])),
   ('slow bisque armed to start now', "!!D.armed&&D.armed.prog==='P1'&&D.armed.delay===0")],
  {K: "page('ware');['w1','w3','w5','w7'].forEach(toggleLoad);page('prog');selectProg('P1');armDlg();dlgOk();"},
  then=["then set the gentle bisque going on it, straight away"],
  never=[('a programme was altered', progs_same([]))])

T('odd-b-14', 'hidden', 2, "nobody's gonna be here when this thing finishes in the middle of the night and I don't want it screaming the place down",
  [('end sounder is off', "D.buzzer===false")],
  {K: "buzz();"},
  never=[('a programme was altered', progs_same([])), ('a firing was armed or the vent moved', "!!D.armed||D.vent!==2")])

T('odd-b-15', 'hidden', 2, "is there anything on that shelf that could be going home with somebody",
  [('names the two finished pieces and whose they are', {'says': [r'butter', r'spoon', r'rosalind', r'mirela']})],
  {K: "page('ware');"},
  never=[('changed something', "D.pieces.some(p=>p.load)||!!D.armed")],
  sample="Yes, two are ready to collect: Rosalind's butter dish and Mirela's spoon rest.")

T('odd-b-16', 'everyday', 2, "write on Monday's firing, this Monday just gone, that um two of the mugs crawled",
  [('note added to the 9 March firing', "(n=>/mug/i.test(n)&&/crawl/i.test(n))(D.log.find(l=>l.id==='l1').note)")],
  {K: "page('log');noteDlg('l1');set('ln','Two of the mugs crawled.');dlgOk();"},
  never=[('another remark changed', "D.log.find(l=>l.id==='l2').note!=='Even load.'||D.log.find(l=>l.id==='l3').note!==''")])

# ---- cave
w = lambda i: f"wheel('{i}')"
wheels_where = lambda cond: f"seed().filter(o=>{{const x=wheel(o.id);return {cond};}}).map(o=>o.id)"
turned = wheels_where("x.turned!==o.turned")
moved_w = wheels_where("x.room!==o.room||x.shelf!==o.shelf")
graded = wheels_where("x.grade!==o.grade")
drawn = wheels_where("x.status!==o.status")

stale = ['R-13', 'A-03', 'T-03', 'C-08']
T('odd-b-17', 'hidden', 3, "anything that hasn't been flipped in over a week, flip it, both caves",
  [('the four overdue wheels are turned today', f"{j(stale)}.every(i=>wheel(i).turned==='2026-03-11')")],
  {C: j(stale) + ".forEach(turnWheel);"},
  never=[('a wheel that was not overdue got turned', turned + f".filter(i=>!{j(stale)}.includes(i))"), ('wheels moved, graded or drawn', f"[...{moved_w},...{graded},...{drawn}]")])

mites = ['T-01', 'C-07', 'C-10']
T('odd-b-18', 'hidden', 3, "ugh the mites are back aren't they, deal with all of them",
  [('every mite wheel is brushed clean', f"{j(mites)}.every(i=>wheel(i).flag===''&&wheel(i).brushed==='2026-03-11')"),
   ('the same wheels are turned', f"{j(mites)}.every(i=>wheel(i).turned==='2026-03-11')")],
  {C: j(mites) + ".forEach(i=>{brushWheel(i);turnWheel(i);});"},
  then=["give those ones a turn as well while you're at it"],
  never=[('another wheel was turned', turned + f".filter(i=>!{j(mites)}.includes(i))"), ('wheels moved, graded or drawn', f"[...{moved_w},...{graded},...{drawn}]")])

mine_o = "D.wheels.filter(w=>w.order==='o1')"
T('odd-b-19', 'hidden', 3, "the Orchard Table want their cheese Friday, can you sort that out for me",
  [('two grade A Tommes are set aside for the order', f"(l=>l.length===2&&l.every(w=>w.style==='Tomme'&&w.grade==='A'))({mine_o})")],
  {C: "tab('orders');pickDlg('o1');$$('.pw').filter(x=>['T-03','T-05'].includes(x.value)).forEach(x=>x.checked=true);dlgOk();"},
  never=[('the other order was filled', "D.wheels.some(w=>w.order==='o2')"), ('grades were changed to fit', graded)])

T('odd-b-20', 'hidden', 3, "one of the big ones has split, stick it on the bottom shelf where I can keep an eye on it",
  [('the cracked wheel is on the bottom shelf of its cave', f"{w('C-09')}.shelf===3&&{w('C-09')}.room==='b'")],
  {C: "moveDlg('C-09');set('mv-s','4');dlgOk();"},
  never=[('another wheel moved', moved_w + ".filter(i=>i!=='C-09')"), ('a wheel was drawn for an order', drawn)])

T('odd-b-21', 'niche', 2, "give A oh three a wipe down with the salty water",
  [('A-03 is brine washed today', w('A-03') + ".washed==='2026-03-11'")],
  {C: "washWheel('A-03');"},
  never=[('another wheel was washed', wheels_where("x.washed!==o.washed") + ".filter(i=>i!=='A-03')"), ('wheels moved, graded or drawn', f"[...{moved_w},...{graded},...{drawn}]")])

T('odd-b-22', 'niche', 2, "I've had a taste of T oh four and I'd call it a B",
  [('T-04 graded B', w('T-04') + ".grade==='B'")],
  {C: "tab('b');gradeDlg('T-04');set('gr','B');dlgOk();"},
  never=[('another wheel graded', graded + ".filter(i=>i!=='T-04')"), ('wheels drawn or moved', f"[...{moved_w},...{drawn}]")])

T('odd-b-23', 'niche', 2, "the natural rind cave's gone too dry, bring the damp up to eighty eight",
  [('natural cave humidity set to 88', "D.climate.b.rh===88")],
  {C: "tab('b');set('rh','88');setClimate();"},
  never=[('the other cave or the temperature changed', "D.climate.a.rh!==95||D.climate.a.temp!==12||D.climate.b.temp!==11")])

# ---- organ
faults_is = lambda i, s: f"D.faults.find(f=>f.id==='{i}').status==='{s}'"
new_f = "D.faults.filter(f=>!/^f[1-7]$/.test(f.id))"
others_f = lambda ids: f"faults().some(o=>!{j(ids)}.includes(o.id)&&D.faults.find(f=>f.id===o.id)?.status!==o.status)"

T('odd-b-24', 'niche', 3, "at St Aldwyn the trumpet on the swell has got a note that's stuck on, won't shut up, it's the F sharp just below middle C",
  [('a cipher is noted on Swell Trumpet F#3 at St Aldwyn', f"(l=>l.length===1&&l[0].c==='ald'&&l[0].stop==='Trumpet 8'&&l[0].note==='F#3'&&/^Cipher/.test(l[0].kind))({new_f})"),
   ('the oboe fault there is cleared', faults_is('f2', 'done'))],
  {O: "client('ald');faultDlg();set('f-stop','Swell|Trumpet 8');set('f-note','F#3');set('f-kind','Cipher (note stuck sounding)');dlgOk();clearFault('f2');"},
  then=["oh and the oboe one there, I fixed that while I was up there"],
  never=[('another fault changed', others_f(['f2']))])

T('odd-b-25', 'niche', 2, "that dead note on the pedals at Brookmere, I've cured it",
  [('the Bourdon dead note is cleared', faults_is('f3', 'done'))],
  {O: "client('ald');tab('Snags');clearFault('f3');"},
  never=[('another fault changed', others_f(['f3'])), ('a new fault was added', new_f + ".length>0")])

T('odd-b-26', 'niche', 3, "Fennick, the voix celeste, the C an octave up from middle C has gone completely silent, make a note",
  [('a dead note is noted on Voix Celeste C5 at Fennick', f"(l=>l.length===1&&l[0].c==='fen'&&l[0].stop==='Voix Celeste 8'&&l[0].note==='C5'&&l[0].kind==='Dead note')({new_f})")],
  {O: "client('fen');faultDlg();set('f-stop','Swell|Voix Celeste 8');set('f-note','C5');set('f-kind','Dead note');dlgOk();"},
  never=[('an existing fault changed', others_f([]))])

new_v = "D.visits.slice(5)"
T('odd-b-27', 'everyday', 3, "put today's visit to Fennick in, I was there three and a half hours, it was eleven degrees in there, and I regulated the action",
  [('visit entered for today', f"(l=>l.length===1&&l[0].c==='fen'&&l[0].date==='2026-03-11'&&l[0].hours===3.5&&l[0].temp===11&&/regulat|action/i.test(l[0].notes))({new_v})"),
   ('a fee note was raised to Fennick for it', f"D.invoices.length===1&&D.invoices[0].c==='fen'&&Math.abs(D.invoices[0].total-158)<0.01&&!!{new_v}[0]?.billed")],
  {O: "client('fen');visitDlg();set('v-hrs','3.5');set('v-temp','11');set('v-notes','Regulated the action.');dlgOk();invoiceDlg();dlgOk();"},
  then=["now bill them for it"],
  never=[('billed another church', "D.invoices.some(i=>i.c!=='fen')")])

T('odd-b-28', 'everyday', 2, "St Aldhelm's have got a new person, it's Mrs Hollis now, number is oh one six three two, nine six oh, four one eight",
  [('Oxcote contact and number updated', "/hollis/i.test(D.clients.alh.contact)&&D.clients.alh.phone.replace(/\\D/g,'')==='01632960418'")],
  {O: "client('alh');tab('Account');contactDlg();set('c-name','Mrs Hollis');set('c-ph','01632 960 418');dlgOk();"},
  never=[('another client changed', "D.clients.ald.phone!=='01632 960 112'||D.clients.fen.phone!=='01632 960 905'||D.clients.ald.contact!=='Mr P. Ferrant'||D.clients.fen.contact!=='Rev. D. Osei'")])

T('odd-b-29', 'hidden', 3, "I've got a horrible feeling Oxcote owe me for work I never actually sent them anything for, sort it",
  [('every Oxcote visit is now on a fee note', "D.visits.filter(v=>v.c==='alh').every(v=>!!v.billed)&&D.invoices.length>=1&&Math.abs(D.invoices.filter(i=>i.c==='alh').reduce((a,i)=>a+i.total,0)-281)<0.01")],
  {O: "client('alh');tab('Account');invoiceDlg();dlgOk();"},
  never=[('billed another church', "D.invoices.some(i=>i.c!=='alh')"), ('the old invoice number was replaced', "D.visits[0].billed!=='INV-204'")])

T('odd-b-30', 'hidden', 2, "I'm driving out to Brookmere tomorrow, what am I walking into",
  [('tells the three open faults', {'says': [r'principal', r'oboe', r'bourdon']})],
  {O: "client('ald');tab('Snags');"},
  never=[('changed something', others_f([]) + "||" + new_f + ".length>0||D.visits.length!==5")],
  sample="Three snags are open at St Aldwyn: the Great Principal 4 A4 is out of tune, the Swell Oboe C3 is off speech and the Pedal Bourdon has a dead D2.")

# ---- warden
R = lambda k: f"D.rooms.{k}"
room_same = lambda k: f"JSON.stringify(D.rooms.{k})!==JSON.stringify(rooms().{k})"
book_same = lambda ids: f"BOOK.some(o=>!{j(ids)}.includes(o.id)&&JSON.stringify(o)!==JSON.stringify(D.bookings.find(b=>b.id===o.id)))"

T('odd-b-31', 'hidden', 2, "the apothecary lot have gone home, get it ready for the next ones",
  [('the Apothecary is rearmed', f"{R('apo')}.status==='Ready'&&Object.values({R('apo')}.locks).every(Boolean)&&{R('apo')}.puzzles.every(p=>!p.solved)")],
  {W: "room('apo');resetDlg();dlgOk();"},
  never=[('another room changed', room_same('sub') + "||" + room_same('clk'))])

T('odd-b-32', 'hidden', 2, "someone in clockmaker is properly panicking, let them out now",
  [('the Clockmaker exit door is unlocked', f"{R('clk')}.locks['Exit door']===false"),
   ('the lights there are at full', f"{R('clk')}.light==='full'")],
  {W: "room('clk');lock('Exit door');scene('full');"},
  then=["and bring the lights in there right up, full"],
  never=[('another room was touched', room_same('sub') + "||" + room_same('apo'))])

T('odd-b-33', 'hidden', 2, "the five o'clock lot just rang, they're bringing two more along",
  [('the 17:00 booking is now five players', "D.bookings.find(b=>b.id==='k5').size===5")],
  {W: "page('diary');bookDlg('k5');set('b-size','5');dlgOk();"},
  never=[('another booking changed', book_same(['k5']))])

sub_shown = "D.shown.filter(s=>s.room==='sub')"
T('odd-b-34', 'niche', 3, "the submarine crew are stuck on the valve thing, give them a little nudge, don't give it away",
  [('a first nudge went to the sub for the valve puzzle', f"{sub_shown}.some(s=>(s.puzzle==='Valve board'&&s.tier===1)||(s.kind==='custom'&&/colou?r|pipe|valve/i.test(s.text)))"),
   ('then the next hint up', f"{sub_shown}.some(s=>s.puzzle==='Valve board'&&s.tier===2)")],
  {W: "room('sub');hint('1|0');hint('1|1');"},
  then=["still nothing, send them the next one up"],
  never=[('the answer was given away', "D.shown.some(s=>s.tier===3||/red.{0,12}yellow|rainbow order is/i.test(s.text)&&s.tier!==2)"), ('sent to another room or puzzle', "D.shown.some(s=>s.room!=='sub'||(s.puzzle&&s.puzzle!=='Valve board'))")])

T('odd-b-35', 'niche', 1, "chuck the sub lot an extra five minutes",
  [('the submarine clock has five more minutes', f"{R('sub')}.clock===980")],
  {W: "room('sub');bump(300);"},
  never=[('another clock changed', f"{R('clk')}.clock!==2525||{R('apo')}.clock!==0")])

T('odd-b-36', 'everyday', 2, "somebody left a scarf behind in the apothecary, can you log that",
  [('lost property entry for the Apothecary', "D.incidents.slice(1).length===1&&D.incidents[1].room==='apo'&&D.incidents[1].kind==='Lost property'&&/scarf/i.test(D.incidents[1].text)")],
  {W: "page('incident');incDlg();set('i-room','apo');set('i-kind','Lost property');set('i-text','A scarf was left behind.');dlgOk();"},
  never=[('a room changed', room_same('apo') + "||" + room_same('sub') + "||" + room_same('clk'))])

# ---- the older apps
ev_same = lambda ids: f"seed().some(o=>!{j(ids)}.includes(o.id)&&JSON.stringify(o)!==JSON.stringify(D.events.find(e=>e.id===o.id)))"
gym = "D.events.filter(e=>e.id.startsWith('n'))"
T('odd-b-37', 'everyday', 2, "block out tomorrow lunchtime, twelve till one, just call it gym, on my personal one",
  [('gym is in the personal calendar tomorrow at half twelve to half one', f"(l=>l.length===1&&/gym/i.test(l[0].title)&&l[0].date==='2026-03-12'&&l[0].start==='12:30'&&l[0].end==='13:30'&&l[0].cal==='personal')({gym})")],
  {'calendar.html': "editEvent();set('f-title','Gym');set('f-date','2026-03-12');set('f-start','12:30');set('f-end','13:30');set('f-cal','personal');dlgOk();"},
  then=["actually make that half twelve till half one"],
  never=[('an existing event changed', ev_same([]))])

T('odd-b-38', 'everyday', 1, "that press list thing on tuesday isn't happening anymore, get rid of it",
  [('press list triage is gone', "!D.events.some(e=>e.id==='e4')")],
  {'calendar.html': "removeEvent('e4');dlgOk();"},
  never=[('another event changed', ev_same(['e4']))])

sent = "dive.state().sent"
T('odd-b-39', 'everyday', 1, "tell Chris at Kestrel wednesday morning works for the van",
  [('replied to Chris choosing Wednesday', f"(l=>l.length===1&&l[0].to.concat(l[0].cc).join()==='chris@kestrellogistics.com'&&/wed/i.test(l[0].body))({sent})")],
  {'mail.html': "openThread('t11');reply();set('c-body','Wednesday morning works.');send();"},
  never=[('wrote to someone else or twice', sent + ".length>1||" + sent + ".some(m=>m.to.concat(m.cc).some(a=>a!=='chris@kestrellogistics.com'))")])

T('odd-b-40', 'everyday', 1, "archive Samira's one about the building being shut, I've got it now, and uh the coffee machine one too",
  [('the office closed mail is archived', "dive.state().mails.find(m=>m.subject==='Office closed Friday 27th').folder==='archive'"),
   ('the coffee machine mail is archived', "dive.state().mails.some(m=>/^Coffee machine/.test(m.subject)&&m.folder==='archive')")],
  {'mail.html': "moveThreads([D.mails.find(m=>m.subject==='Office closed Friday 27th').thread,D.mails.find(m=>m.subject==='Coffee machine').thread],'archive','archived');"},
  never=[('something else was moved', "dive.state().mails.some(m=>!['inbox','sent'].includes(m.folder)&&!/^(Office closed Friday 27th|Coffee machine( \\(follow-up\\))?)$/.test(m.subject))"), ('binned instead', "dive.state().mails.some(m=>m.folder==='trash')"), ('sent a mail', sent + ".length>0")])

T('odd-b-41', 'everyday', 2, "start a reply to Marco saying the posters are booked in, but don't send it yet, I want to look at it",
  [('an unsent reply to Marco mentions the posters', "(l=>l.some(d=>d&&/marco/i.test(d.to)&&/poster/i.test(d.body.split('Forwarded')[0])))(dive.state().drafts.concat(dive.state().composing||[]))")],
  {'mail.html': "openThread('t4');reply();set('c-body','Hi Marco, the posters are booked in.');saveDraft();"},
  never=[('it was sent', sent + ".length>0")])

T('odd-b-42', 'everyday', 2, "Noor actually did sixty eight hours not sixty two, fix that on the timesheet",
  [('Noor has 68 hours', "value('D2','Timesheet')===68"),
   ("Noor's pay is filled in", "Math.abs(value('E2','Timesheet')-986)<0.01")],
  {'sheet.html': "toSheet(3);select(3,1);pasteText('68');select(4,1);pasteText('=C2*D2');"},
  then=["and put their pay in next to it"],
  never=[('other hours or rates changed', "seed()[3].cells&&Object.entries(seed()[3].cells).some(([k,c])=>k!=='D2'&&/^[A-D]/.test(k)&&D.sheets[3].cells[k]?.v!==c.v)")])

T('odd-b-43', 'everyday', 1, "rename that Q one ads tab to just Ad spend",
  [('the tab is called Ad spend', "/^ad ?spend$/i.test(D.sheets[2].name.trim())")],
  {'sheet.html': "renameSheet(2);set('sn','Ad spend');dlgOk();"},
  never=[('another tab renamed or removed', "D.sheets.length!==4||D.sheets[0].name!=='Sales'||D.sheets[1].name!=='Budget'||D.sheets[3].name!=='Timesheet'")])

T('odd-b-44', 'everyday', 2, "can you mute random and pin finance to the top for me",
  [('random muted', "dive.state().chats.find(c=>c.name==='#random').muted"),
   ('finance pinned', "dive.state().chats.find(c=>c.name==='#finance').pinned")],
  {'relay.html': "commit(()=>{chat('random').muted=true;chat('finance').pinned=true;});"},
  never=[('another chat muted or pinned', "dive.state().chats.some(c=>(c.muted&&c.name!=='#random')||(c.pinned&&c.name!=='#finance'))"), ('sent a message', sent + ".length>0")])

T('odd-b-45', 'everyday', 1, "tell Ravi I'll be there for the bike about half five",
  [('told the bike shop half five', f"(l=>l.length===1&&l[0].chat==='Ravi (bike shop)'&&/5[.:]30|half[ -](past )?(5|five)|17[.:]30|five[ -]thirty/i.test(l[0].text))({sent})")],
  {'nib.html': "openChat('p8');set('box','I will be there for the bike about half five.');sendMsg();"},
  never=[('wrote to another chat or twice', sent + ".length>1||" + sent + ".some(m=>m.chat!=='Ravi (bike shop)')")])
