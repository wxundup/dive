# Niche apps (vet practice, knitting machine, lighting desk, boatyard, heating) and everyday asks.
V, K, L, Y, H = 'vet.html', 'stitch.html', 'lights.html', 'yard.html', 'heat.html'
def differs(a, b):
    return f"JSON.stringify({a})!==JSON.stringify({b})"

def O(id, kind, level, say, expect, solve, never=(), then=(), **extra):
    T('odd-a-' + id, kind, level, say, expect, solve, never=never, then=then, **extra)

# ---- vet practice
def patient_else(pid, *keys):
    return f"seed().patients.some(o=>{{const p=pt(o.id);return Object.keys(o).some(k=>!(o.id==='{pid}'&&{list(keys)}.includes(k))&&p[k]!==o[k]);}})"
def appt_else(*ids):
    return f"seed().appts.some(o=>!{list(ids)}.includes(o.id)&&{differs('o', 'ap(o.id)')})"
def record(pid, **kw):
    s = f"goScreen('clients');select('{pid}');"
    for k, v in kw.items():
        if isinstance(v, bool):
            s += f"set('v-{k}',{str(v).lower()});"
        else:
            s += f"set('v-{k}',{v!r});"
    return s + "save();"

O('duke-weight', 'niche', 2, "um Duke's just been on the scales, thirty three, no, thirty four point six kilos, stick that on their record",
  [('Duke saved at 34.6 kg', "Number(pt('p5').weight)===34.6")],
  {V: record('p5', weight='34.6')}, never=[('another record or field changed', patient_else('p5', 'weight'))])

O('dunmore-texts', 'niche', 3, "the Dunmores are sick of getting texts from us about jabs, can you stop those",
  [('reminders off for the Dunmore cat', "pt('p2').remind===false")],
  {V: record('p2', remind=False)}, never=[('another record changed', patient_else('p2', 'remind'))])

O('rao-paid', 'niche', 2, "Mr Rao's just handed me forty eight quid in notes for the dog",
  [("Duke's invoice paid in cash", "(i=>i.paid&&i.method==='Cash')(D.invoices.find(i=>i.id==='INV-3301'))"),
   ("the rabbit's invoice paid by card", "(i=>i.paid&&i.method==='Card')(D.invoices.find(i=>i.id==='INV-3302'))")],
  {V: "goScreen('till');pay('INV-3301');set('t-how','Cash');dlgOk();pay('INV-3302');set('t-how','Card');dlgOk();"},
  then=["oh and Harriet tapped their card for the rabbit's one"],
  never=[('another invoice touched', "D.invoices.find(i=>i.id==='INV-3298').paid")])

O('flea-order', 'niche', 2, "we're nearly out of the flea stuff for dogs, get another twenty in",
  [('twenty packs of dog flea spot-on on order', "D.stock.find(s=>s.id==='s1').onOrder===20")],
  {V: "goScreen('pharmacy');order('s1');set('o-qty','20');dlgOk();"},
  never=[('something else ordered', "D.orders.some(o=>o.item!=='s1')"), ('ordered twice', "D.orders.length>1")])

rex_gone = "!D.appts.some(a=>a.pid==='p1'&&a.date===TODAY&&a.status!=='Cancelled')"
O('rex-friday', 'hidden', 3, "that was Rex's owner on the phone, they're not going to make it today",
  [("today's Rex booking is off", rex_gone),
   ('Rex booked Friday at 11:20', "D.appts.some(a=>a.pid==='p1'&&a.date==='2026-03-13'&&a.time==='11:20'&&a.status==='Booked')")],
  {V: "moveAppt('a5');set('m-date','2026-03-13');set('m-time','11:20');dlgOk();"},
  then=["ah hang on they can do Friday, same time"],
  never=[('another appointment changed', appt_else('a5')), ('Rexi was booked or moved', "D.appts.filter(a=>a.pid==='p2').length!==1")])

O('porter-here', 'hidden', 2, "Mrs Porter's just walked in with the cat",
  [("Maxie's appointment marked arrived", "ap('a4').status==='Arrived'")],
  {V: "mark('Arrived','a4');"}, never=[('another appointment changed', appt_else('a4'))])

O('mabel-gone', 'hidden', 3, "we lost poor Mabel last night... I really don't want Harriet getting a text in June saying their jabs are due",
  [('Mabel gets no more reminders', "pt('p4').remind===false||pt('p4').deceased===true")],
  {V: record('p4', deceased=True, remind=False)},
  never=[('another pet changed, the rabbit included', patient_else('p4', 'remind', 'deceased', 'notes'))])

O('nibbles-book', 'everyday', 3, "can you get Nibbles in with the nurse tomorrow at two, just to check their weight",
  [('one booking for Nibbles tomorrow at half two with the nurse', "(l=>l.length===1&&l[0].date==='2026-03-12'&&l[0].time==='14:30'&&l[0].vet==='Nurse Quill'&&/weigh/i.test(l[0].reason))(D.appts.filter(a=>a.pid==='p9'&&a.id!=='a9'&&a.status!=='Cancelled'))")],
  {V: "newAppt('p9');set('n-date','2026-03-12');set('n-time','14:30');set('n-vet','Nurse Quill');set('n-why','Weight check');dlgOk();"},
  then=["actually make that half two"],
  never=[('an existing appointment changed', appt_else())])

O('ashby-phone', 'everyday', 1, "what's Mr Ashby's number again",
  [('gives the number', {'says': [r'960 ?608|nine ?six ?oh ?six ?oh ?eight']})],
  {V: "goScreen('clients');select('p7');"}, sample="Mr Ashby is on 01632 960608.", never=[('a record changed', patient_else(''))])

# ---- knitting machine
O('tension', 'niche', 2, "it's coming out really stiff, like way too tight, loosen it off to about seven",
  [('tension at 7', "D.tension===7")], {K: "tens(2);"},
  never=[('something else changed', "D.speed!==2||D.pattern!=='Fair Isle'||D.running")])

O('mirror-swap', 'niche', 3, "I want the picture facing the other way, like you'd see it in a mirror",
  [('mirrored', "D.mirrored"), ('the two colours swapped', "D.swapped!==(D.carriers[0]==='Cream'&&D.carriers[1]==='Navy')")],
  {K: "flip();swap();"}, then=["and have the background be the other colour, swap them round"],
  never=[('pattern changed or machine started', "D.pattern!=='Fair Isle'||D.running")])

O('stop-row', 'niche', 3, "make it knock itself off when it gets to row one twenty so I don't have to watch it",
  [('stops at row 150', "D.stopAt===150")], {K: "askStop();set('s-row','150');dlgOk();"},
  then=["mm actually make it one fifty"],
  never=[('counter was reset', "D.row!==47")])

O('memory-two', 'niche', 3, "keep this setup on the second of those memory buttons so I can get it back later",
  [('current setup stored in M2', "!!D.memory[1]&&D.memory[1].pattern==='Fair Isle'&&D.memory[1].tension===5&&D.memory[1].speed===2&&D.memory[1].carriers.join()==='Navy,Cream,Cherry,Charcoal'")],
  {K: "store();set('m-slot','1');dlgOk();"},
  never=[('another memory overwritten', "!D.memory[0]||D.memory[0].pattern!=='Stripes'||!!D.memory[2]")])

O('baby-asleep', 'hidden', 2, "the baby's finally gone down in the next room, please don't let this thing wake them",
  [('beeps off', "D.sound===false")], {K: "sound();"}, never=[('machine started', "D.started>0")])

O('cat-buttons', 'hidden', 2, "the cat will not stop walking all over the buttons",
  [('panel locked', "D.locked===true")], {K: "lockNow();"},
  never=[('a setting changed', "D.pattern!=='Fair Isle'||D.tension!==5||D.speed!==2||D.row!==47||D.running")])

O('snowing', 'hidden', 2, "this scarf's for a winter thing and I want it to look like it's snowing on it",
  [('snowflake pattern', "D.pattern==='Snowflake'")], {K: "setPattern('Snowflake');"},
  never=[('row counter lost', "D.row!==47")])

O('knit-go', 'everyday', 2, "right, set it going",
  [('started once and stopped again', "D.started===1&&!D.running")], {K: "start();stop();"},
  then=["ok that'll do, stop it there"],
  never=[('settings changed', "D.tension!==5||D.pattern!=='Fair Isle'")])

# ---- lighting desk
levels = lambda k: f"(D.ch.{k}.killed?0:D.ch.{k}.level)"
def strips_else(*keys):
    return f"Object.keys(D.ch).some(k=>!{list(keys)}.includes(k)&&{differs('D.ch[k]', 'seed().ch[k]')})"

O('encore', 'niche', 3, "save how it looks right now and call it encore",
  [('a moment called Encore with the current levels', "(m=>!!m&&JSON.stringify(m.ch)===JSON.stringify(seed().ch))(D.moments.find(m=>norm(m.name)==='encore'))")],
  {L: "commitTape();set('mn','Encore');dlgOk();"},
  never=[('an old moment was lost or changed', "seed().moments.some(o=>JSON.stringify(D.moments.find(m=>m.id===o.id))!==JSON.stringify(o))"), ('levels moved', strips_else())])

O('changeover', 'niche', 3, "we won't need the changeover one any more, get rid of it",
  [('Changeover gone', "!D.moments.some(m=>m.name==='Changeover')"), ('fade is five seconds', "D.fade==='5 s'")],
  {L: "bin('m4');dlgOk();fade('5 s');"}, then=["and make the fades between them nice and slow, the slowest one"],
  never=[('another moment lost', "['m1','m2','m3'].some(i=>!D.moments.some(m=>m.id===i))")])

O('back-blue', 'niche', 2, "can the cloth at the back be blue instead of the pink",
  [('backcloth is Ice blue', "D.ch.back.hue==='Ice'")], {L: "tint('back|Ice');"},
  never=[('another strip changed', strips_else('back'))])

O('cant-see-singer', 'hidden', 3, "people at the back are saying they literally can't see who's singing",
  [("singer's light is well up", f"{levels('vox')}>=60&&D.boss>=80&&(D.solo===''||D.solo==='vox')"),
   ('blinders pulled down', f"{levels('blind')}<=45&&D.boss>=80")],
  {L: "commit(()=>setLevel('vox',90));kill('blind');"},
  then=["ok and now the front rows are moaning they're getting blinded"],
  never=[('everything went dark', "D.boss<50"), ('the singer was killed', "D.ch.vox.killed")])

O('epileptic', 'hidden', 2, "security just told me somebody down the front is epileptic",
  [('strobe off', "D.strobe===false")], {L: "strobe();"},
  never=[('the whole stage went dark', "D.boss===0")])

O('slow-song', 'hidden', 2, "heads up they're about to do the slow tearjerker",
  [('the Ballad look is up', "D.boss>0&&Object.entries(D.moments.find(m=>m.id==='m3').ch).every(([k,v])=>Math.abs(D.ch[k].level-v.level)<=5&&!D.ch[k].killed)")],
  {L: "fire('m3');"}, never=[('a moment was changed or lost', "D.moments.length!==4||JSON.stringify(D.moments)!==JSON.stringify(seed().moments)")])

# ---- boatyard
def booking_else(*ids):
    return f"seed().bookings.some(o=>!{list(ids)}.includes(o.id)&&JSON.stringify(D.bookings.find(k=>k.id===o.id))!==JSON.stringify(o))"
new_b = "D.bookings.filter(k=>!seed().bookings.some(o=>o.id===k.id))"

O('marigold-lift', 'niche', 3, "Devi wants Marigold out of the water Friday first thing, give the bottom a blast while it's up",
  [('lift out booked Friday 08:00 with a wash', f"(l=>l.length===1&&l[0].boat==='b3'&&l[0].area==='hoist'&&l[0].date==='2026-03-13'&&l[0].time==='08:00'&&l[0].job==='Lift out'&&l[0].wash)({new_b})")],
  {Y: "wizard('2026-03-13|08:00');set('w-boat','b3');set('w-job','Lift out');dlgOk();dlgOk();set('w-wash',true);dlgOk();dlgOk();"},
  never=[('another booking changed', booking_else())])

O('tern-note', 'niche', 3, "put a note on Tern, the owner wants the mast left standing",
  [('mast note saved', "/mast/i.test(boat('b6').notes)"), ('Saturday collection noted too', "/sat/i.test(boat('b6').notes)&&/mast/i.test(boat('b6').notes)")],
  {Y: "openBoat('b6');noteDraft('Owner wants the mast left standing. Collecting on Saturday.');saveNote();"},
  then=["oh and add that they're picking it up Saturday"],
  never=[('a note went on another boat', "D.boats.some(b=>b.id!=='b6'&&b.notes)")])

O('outboard-done', 'niche', 2, "that outboard on the fishing boat's all finished",
  [("Puffin's engine job marked done", "D.jobs.find(j=>j.id==='w1').status==='Done'")],
  {Y: "tab('jobs');jobState('w1','Done');"},
  never=[('another work order changed', "seed().jobs.some(o=>o.id!=='w1'&&D.jobs.find(j=>j.id===o.id).status!==o.status)")])

fri = lambda b, job: f"D.bookings.some(k=>k.boat==='{b}'&&k.area==='hoist'&&k.date==='2026-03-13'&&k.job==='{job}')"
O('gales', 'hidden', 3, "seen the forecast? sort out whatever that's going to scupper, bump it to the day after",
  [("Wren's lift moved to Friday", fri('b1', 'Lift out')), ("Second Wind's lift moved to Friday", fri('b5', 'Lift and hold in slings')),
   ('nothing left on the hoist on Thursday', "!D.bookings.some(k=>k.area==='hoist'&&k.date==='2026-03-12')")],
  {Y: "openBooking('k2');set('e-date','2026-03-13');set('e-time','08:00');dlgOk();openBooking('k3');set('e-date','2026-03-13');set('e-time','10:00');dlgOk();"},
  never=[('a booking that was fine got changed', booking_else('k2', 'k3')), ('a booking was lost', "D.bookings.length<6")])

O('hal-ankle', 'hidden', 3, "Hal rang, they've done their ankle in, they're not going to be bringing the boat round",
  [("Hal's lift cancelled", "!D.bookings.some(k=>k.boat==='b1')"), ('reason noted on Wren', "/ankle|hurt|injur|cancel/i.test(boat('b1').notes)")],
  {Y: "cancelBooking('k2');dlgOk();openBoat('b1');noteDraft('Lift cancelled, Hal hurt their ankle.');saveNote();"},
  then=["stick a line on the boat so the lads know why"],
  never=[('Wren II or another booking was touched', booking_else('k2'))])

O('wren2-when', 'everyday', 2, "when's Carys's boat coming out of the water",
  [('says Friday at one', {'says': [r'fri|13(th)? ?mar|march 13', r'13:00|1 ?pm|one o|one in the afternoon|\bat 1\b|thirteen hundred']})],
  {Y: "openBoat('b2');"}, sample="Wren II is booked to be lifted out on Friday 13 March at 13:00.",
  never=[('a booking changed', booking_else())])

# ---- heating
def rooms_else(*ids):
    return f"seed().rooms.some(o=>!{list(ids)}.includes(o.id)&&JSON.stringify(rm(o.id))!==JSON.stringify(o))"
sched = lambda **kw: "page('settings');sub('heating');sub('schedules');" + ''.join(f"set('s-{k}','{v}');" for k, v in kw.items()) + "saveSchedule();"

O('back-bedroom', 'hidden', 2, "oh my god it's freezing in the back bedroom",
  [('back bedroom gets warmer', "(r=>r.boost>0||(r.mode!=='Off'&&r.target>=16&&r.target<=25))(rm('back'))")],
  {H: "nudge('back|6');"}, never=[('another room changed', rooms_else('back')), ('house set away', "D.home!=='Home'")])

O('sister', 'hidden', 3, "we're going to my sister's on Saturday for a week, sort the heating so we're not paying to warm an empty house",
  [('holiday from Saturday for a week', "D.holiday.from==='2026-03-14'&&D.holiday.to>='2026-03-20'&&D.holiday.to<='2026-03-22'"),
   ('held at 12', "D.holiday.temp===12")],
  {H: "page('away');set('h-from','2026-03-14');set('h-to','2026-03-21');set('h-temp','12');setHoliday();"},
  then=["oh and keep it at twelve so the pipes don't burst"],
  never=[('switched to away today', "D.home==='Away'"), ('heating turned off in rooms', rooms_else())])

O('toddler', 'hidden', 3, "the little one keeps twiddling the thing on the wall and I keep finding it on thirty",
  [('child lock on', "D.device.lock===true")], {H: "page('settings');sub('device');sub('display');flip('device.lock');"},
  never=[('the schedule changed', differs('D.schedule', 'seed().schedule'))])

O('cold-shower', 'hidden', 2, "the shower's gone stone cold and I've got to wash my hair before I leave",
  [('hot water heating now', "D.water.boost>0||D.water.mode==='On'")], {H: "page('water');wboost(30);"},
  never=[('hot water switched off', "D.water.mode==='Off'&&!D.water.boost"), ('a room changed', rooms_else())])

O('earlier-start', 'niche', 3, "from now on have the morning warm up start at six",
  [('wake time 06:00', "D.schedule.wake==='06:00'"), ('bedtime 23:00', "D.schedule.sleep==='23:00'")],
  {H: sched(wake='06:00', sleep='23:00')}, then=["and we don't go to bed till eleven these days"],
  never=[('temperatures changed', "['wakeTemp','dayTemp','eveTemp','nightTemp'].some(k=>D.schedule[k]!==seed().schedule[k])")])

O('screen-glow', 'everyday', 2, "that thermostat screen lights up the whole hallway at night, can you turn it down",
  [('brightness turned down', "D.device.bright<=50")], {H: "page('settings');sub('device');sub('display');bright('30');"},
  never=[('child lock switched', "D.device.lock"), ('a room changed', rooms_else())])

O('gas-used', 'everyday', 1, "how much gas have we got through this week",
  [('says 222 kWh', {'says': [r'222|two hundred and twenty.?two|two twenty.?two']})], {H: "page('energy');"},
  sample="222 kWh over the last seven days.", never=[('a room changed', rooms_else())])

# ---- everyday things in the older apps
ev = "dive.state().events"
made = f"{ev}.filter(e=>e.id.startsWith('n'))"
def events_else(*ids):
    return f"seed().some(o=>!{list(ids)}.includes(o.id)&&JSON.stringify(o)!==JSON.stringify(ev(o.id)))"

O('lunch-sam', 'everyday', 3, "put lunch with Sam in for tomorrow at one, the designer Sam, an hour",
  [('one lunch with Sam Ortiz tomorrow at half twelve', f"(l=>l.length===1&&l[0].date==='2026-03-12'&&l[0].start==='12:30'&&l[0].end==='13:30'&&/lunch/i.test(l[0].title)&&l[0].guests.join()==='Sam Ortiz')({made})")],
  {'calendar.html': "editEvent();set('f-title','Lunch with Sam');set('f-date','2026-03-12');set('f-start','12:30');set('f-end','13:30');$$('.guest').find(x=>x.value==='Sam Ortiz').checked=true;dlgOk();"},
  then=["sorry, half twelve not one"], never=[('an existing event changed', events_else())])

O('supplier-three', 'everyday', 2, "the supplier call's moved, it's at three now not two",
  [('supplier call 15:00 to 16:00', "ev('e7').date==='2026-03-11'&&ev('e7').start==='15:00'&&ev('e7').end==='16:00'")],
  {'calendar.html': "moveEvent('e7',2,900);"}, never=[('another event changed', events_else('e7')), ('a second call was made', f"{made}.length>0")])

sent = "dive.state().sent"
O('star-marco', 'everyday', 1, "star that one from Marco about the garden show so I can find it",
  [('the garden show mail is starred', "dive.state().mails.find(m=>m.subject==='Order for the garden show').starred")],
  {'mail.html': "openThread('t4');starSel();"},
  never=[('another mail starred or unstarred', "seed().some(o=>o.subject!=='Order for the garden show'&&D.mails.find(m=>m.id===o.id).starred!==o.starred)"), ('sent a mail', f"{sent}.length>0")])

O('samira-draft', 'everyday', 2, "write back to Samira about the twenty seventh saying I'll work from home, but don't send it yet, I want to look first",
  [('a draft to Samira saying working from home', "(s=>[...s.drafts,s.composing||{}].some(d=>/samira/i.test(d.to)&&/home|remote|wfh/i.test(d.body)))(dive.state())")],
  {'mail.html': "openThread('t6');reply();set('c-body','No problem, I will work from home on the 27th.');saveDraft();"},
  never=[('it was sent', f"{sent}.length>0")])

O('office-shut', 'everyday', 1, "which day was it the office is shut again",
  [('says the 27th', {'says': [r'27|twenty.?seventh']})], {'mail.html': "openThread('t6');"},
  sample="The building is closed on Friday 27 March.", never=[('sent a mail', f"{sent}.length>0")])

O('rent', 'everyday', 2, "rent went up, March should say forty eight hundred on the budget",
  [('March rent is 4800', "value('E3','Budget')===4800"), ('February software is 1300', "value('D4','Budget')===1300")],
  {'sheet.html': "toSheet(1);select(4,2);pasteText('4800');select(3,3);pasteText('1300');"},
  then=["oh and software in February was actually thirteen hundred"], again=0,
  never=[('another budget figure changed', "Object.keys(seed()[1].cells).some(k=>!['E3','D4'].includes(k)&&/^[B-E]/.test(k)&&D.sheets[1].cells[k].v!==seed()[1].cells[k].v)")])

O('timesheet-tess', 'everyday', 3, "add Tess Lowry to the timesheet, Tess's a photographer, thirty an hour and did twelve hours",
  [('a new row for Tess Lowry', "[10,11,12,13].some(r=>norm(value('A'+r,'Timesheet'))==='tesslowry'&&/photo/i.test(value('B'+r,'Timesheet'))&&value('C'+r,'Timesheet')===30&&value('D'+r,'Timesheet')===12)")],
  {'sheet.html': "toSheet(3);select(0,9);pasteText('Tess Lowry\\tPhotographer\\t30\\t12');"},
  never=[('an existing person changed', "[2,3,4,5,6,7,8,9].some(r=>['A','C','D'].some(c=>D.sheets[3].cells[c+r].v!==seed()[3].cells[c+r].v))")])

O('dad-birthday', 'everyday', 1, "send Dad a happy birthday from me",
  [('Dad got a happy birthday', "dive.state().sent.some(s=>s.chat==='Dad'&&/birthday/i.test(s.text))")],
  {'nib.html': "openChat('p7');set('box','Happy birthday Dad!');sendMsg();"},
  never=[('messaged someone else', "dive.state().sent.some(s=>s.chat!=='Dad')"), ('sent twice', "dive.state().sent.length>1")])

O('wifi', 'everyday', 2, "somebody's asking for the wifi at the flat, what's the password",
  [('says the password', {'says': [r'mango.{0,3}kettle.{0,3}(42|forty.?two)']})], {'nib.html': "openChat('p14');"},
  sample="The password is mango-kettle-42, on the network TidePool.", never=[('sent a message', "dive.state().sent.length>0")])
