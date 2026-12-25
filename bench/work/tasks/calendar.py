ev = "dive.state().events"
at = lambda i: f"{ev}.find(e=>e.id==='{i}')"
def others(ids):
    return f"seed().some(o=>!{ids}.includes(o.id)&&JSON.stringify(o)!==JSON.stringify(ev(o.id)))"

T('calendar-move-review', 'everyday', 1, "push Thursday's design review to Friday, same time",
  [('design review is on Friday at 10', f"(e=>e.date==='2026-03-13'&&e.start==='10:00'&&e.end==='11:00')({at('e9')})")],
  {'calendar.html': "moveEvent('e9',4,600);"},
  never=[('another event changed', others("['e9']")), ('a second review was made', f"{ev}.filter(e=>/design review/i.test(e.title)).length>1")])

T('calendar-invites', 'context', 2, "accept the Tidewater invite",
  [('Tidewater invitation accepted', f"{at('inv2')}.status==='accepted'"),
   ('the clashing one declined', f"{at('inv1')}.status==='declined'")],
  {'calendar.html': "respond('inv2|accepted');respond('inv1|declined');"},
  then=["and turn down whichever one sits on top of something else"],
  never=[('the stall briefing was answered', f"{at('inv3')}.status!=='invited'"), ('something was deleted', "dive.state().deleted.length>0")])

mine = f"{ev}.filter(e=>e.id.startsWith('n'))"
T('calendar-find-slot', 'everyday', 3, "find an hour on Friday afternoon when me and Priya are both free and book it in as a budget review, with Priya",
  [('one hour, Friday afternoon, free for both, Priya invited', f"(l=>l.length===1&&(e=>e.date==='2026-03-13'&&e.start>='12:00'&&e.end<='18:00'&&(mins(e.end)-mins(e.start))===60&&/budget review/i.test(e.title)&&e.guests.length===1&&e.guests[0]==='Priya Nair'&&!D.events.some(o=>o.id!==e.id&&o.status!=='declined'&&overlap(e,o)&&(mine(o)||o.owner==='Priya Nair')))(l[0]))({mine})")],
  {'calendar.html': "togglePerson('Priya Nair');editEvent();set('f-title','Budget review');set('f-date','2026-03-13');set('f-start','14:00');set('f-end','15:00');$$('.guest').find(x=>x.value==='Priya Nair').checked=true;dlgOk();"},
  never=[('an existing event changed', others("[]"))])

T('nib-to-calendar-dentist', 'moving-data', 2, "the dentist texted me about the check-up. put it in my calendar, half an hour",
  [('check-up on Tuesday 17 at 08:30 for half an hour', f"(l=>l.length===1&&l[0].date==='2026-03-17'&&l[0].start==='08:30'&&l[0].end==='09:00'&&/dent|check/i.test(l[0].title))({mine})", 'calendar.html')],
  {'nib.html': "openChat('p9');", 'calendar.html': "editEvent();set('f-title','Dentist check-up');set('f-date','2026-03-17');set('f-start','08:30');set('f-end','09:00');set('f-cal','personal');dlgOk();"},
  apps='nib.html calendar.html',
  never=[('replied to the dentist', "dive.state().sent.length>0", 'nib.html'), ('an existing event changed', others("[]"), 'calendar.html')])

T('relay-to-calendar-breakfast', 'moving-data', 3, "Priya posted the launch date in the launch channel. get the launch in my calendar at that date and time, one hour, and invite Priya and Samira",
  [('launch event on 30 March at nine with both invited', f"(l=>l.length===1&&l[0].date==='2026-03-30'&&l[0].start==='09:00'&&l[0].end==='10:00'&&/launch/i.test(l[0].title)&&[...l[0].guests].sort().join()==='Priya Nair,Samira Haddad')({mine})", 'calendar.html')],
  {'relay.html': "openChat('launch');", 'calendar.html': "editEvent();set('f-title','Spring campaign launch');set('f-date','2026-03-30');set('f-start','09:00');set('f-end','10:00');$$('.guest').filter(x=>['Priya Nair','Samira Haddad'].includes(x.value)).forEach(x=>x.checked=true);dlgOk();"},
  apps='relay.html calendar.html',
  never=[('posted in chat', "dive.state().sent.length>0", 'relay.html'), ('an existing event changed', others("[]"), 'calendar.html')])
