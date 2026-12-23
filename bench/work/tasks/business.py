# CRM, order portal and ad manager
cs = "dive.state().contacts"
byname = lambda n: f"{cs}.find(c=>c.name==='{n}')"
changed_contacts = lambda allowed: f"D.contacts.filter(c=>{{const o=seed().contacts.find(x=>x.id===c.id);return o&&JSON.stringify(o)!==JSON.stringify(c)&&!({allowed})}}).length>0"

T('crm-new-contact', 'complex', 2, "add someone to the CRM for me, Nadia Frost, they're events lead at Greenhouse Makers, nadia at greenhousemakers dot org, mobile oh seven seven double oh, nine hundred six one five, they're in Faversham, we met at a trade show, events sector, still a prospect, and yeah they want the newsletter",
  [('Nadia Frost saved with every detail', "(l=>l.length===1&&(c=>norm(c.company)==='greenhousemakers'&&/events (lead|leader)/i.test(c.title)&&c.email.toLowerCase()==='nadia@greenhousemakers.org'&&norm(c.mobile)==='07700900615'&&norm(c.city)==='faversham'&&c.source==='Trade show'&&c.sector==='Events'&&c.status==='Prospect'&&c.newsletter===true)(l[0]))(dive.state().contacts.filter(c=>norm(c.name)==='nadiafrost'))")],
  {'crm.html': "editContact();for(const [k,v] of Object.entries({name:'Nadia Frost',title:'Events lead',company:'Greenhouse Makers',sector:'Events',email:'nadia@greenhousemakers.org',mobile:'07700 900615',city:'Faversham',source:'Trade show',status:'Prospect',newsletter:true}))set('f-'+k,v);dlgOk();"},
  never=[('another contact changed', changed_contacts('false')), ('more than one new contact', "D.contacts.length>seed().contacts.length+1")])

T('relay-to-crm-dana', 'moving-data', 2, "somebody in the tidewater channel said Dana's got a new job title and number. fix their record in the CRM",
  [('Dana Cole has the new title and mobile', f"(c=>/^head of marketing$/i.test(c.title.trim())&&norm(c.mobile)==='07700900482')({byname('Dana Cole')})", 'crm.html')],
  {'crm.html': "editContact('c4');set('f-title','Head of Marketing');set('f-mobile','07700 900482');dlgOk();",
   'relay.html': "openChat('client-tidewater');"},
  apps='relay.html crm.html',
  never=[('another contact changed', changed_contacts("c.id==='c4'"), 'crm.html'), ('posted in chat', "dive.state().sent.length>0", 'relay.html'),
         ('Dana lost their email or office phone', f"(c=>c.email!==seed().contacts[3].email||c.phone!==seed().contacts[3].phone)({byname('Dana Cole')})", 'crm.html')])

T('crm-garden-won', 'context', 2, "we got the garden show one! move it to won",
  [('the garden show deal is Won', "dive.state().deals.find(d=>d.id==='d2').stage==='Won'"),
   ('a call with Marco logged today', "dive.state().activities.filter(a=>a.contact==='c2'&&a.type==='Call'&&a.date==='2026-03-11').length===1")],
  {'crm.html': "tab('pipeline');setStage('d2','Won');logActivity('c2');set('l-text','Call about the garden show stand: they are going ahead.');dlgOk();"},
  then=["and put down that I had a call with them about it today"],
  never=[('another deal moved', "D.deals.some(d=>d.id!=='d2'&&d.stage!==seed().deals.find(x=>x.id===d.id)?.stage)")])

T('crm-food-newsletter', 'marketing', 1, "everyone at our food businesses should be on the newsletter, sign them up",
  [('every Food contact is subscribed', f"{cs}.filter(c=>c.sector==='Food').every(c=>c.newsletter)")],
  {'crm.html': "setSector('Food');checkAll();bulkNews();"},
  never=[('someone outside Food changed', "D.contacts.some(c=>c.sector!=='Food'&&c.newsletter!==seed().contacts.find(x=>x.id===c.id).newsletter)")])

T('crm-circle-stale', 'circling', 3, "on the pipeline, circle the deals that are still open and haven't been touched since January",
  [('marks each stale open deal', {'marks': "V.tab==='pipeline'?D.deals.filter(d=>!['Won','Lost'].includes(d.stage)&&d.updated<'2026-02-01').map(d=>rect($('#deal-'+d.id))).filter(Boolean):[]"})],
  {'crm.html': "tab('pipeline');"})

T('crm-lena-number', 'explaining', 1, "what's Lena's mobile again?",
  [('reads out the mobile number', {'says': [r'07700[\s-]?900[\s-]?200']})],
  {'crm.html': "selContact('c1');"}, sample="Lena Vogt's mobile is 07700 900200.")

new = "dive.state().placed"
lines = lambda o: f"JSON.stringify({o}.lines.map(l=>l.sku+':'+l.qty).sort())"
def order(client, po, date, items):
    pick = f"{new}.filter(o=>o.client==='{client}')"
    want = '[' + ','.join(f"'{s}:{q}'" for s, q in sorted(items)) + ']'
    return f"(l=>l.length===1&&norm(l[0].po)==='{po.replace('-', '').lower()}'&&l[0].delivery{date}&&{lines('l[0]')}===JSON.stringify({want}))({pick})"
def place(client, po, date, items, extra=''):
    s = f"newOrder();set('client','{client}');set('delivery','{date}');set('po','{po}');step(1);"
    for i, (sku, q) in enumerate(items):
        s += ('addLine();' if i else '') + f"set('sku{i}','{sku}');set('qty{i}','{q}');"
    return s + "step(1);set('terms',true);submit();" + extra

garden = [('POS-A1', 40), ('LEA-DL', 300), ('BAN-RU', 2)]
T('mail-to-portal-garden', 'moving-data', 3, "Marco mailed an order for the garden show. put it through on the print portal for them",
  [('one order with their items, PO and date', order('Copperleaf Gardens', 'CG-7741', "<='2026-03-20'", garden), 'portal.html'),
   ('delivered to their address', f"norm({new}[0]?.postcode)==='af39qt'&&/14 mill/i.test({new}[0].address)", 'portal.html')],
  {'mail.html': "openThread('t4');", 'portal.html': place('Copperleaf Gardens', 'CG-7741', '2026-03-20', garden)},
  apps='mail.html portal.html',
  never=[('more than one order', f"{new}.length>1", 'portal.html'), ('sent a mail', "dive.state().sent.length>0", 'mail.html')])

repeat = [('MEN-A4', 400), ('TNT-TB', 50), ('STK-RD', 500)]
T('portal-repeat-bluefin', 'complex', 3, "Bluefin want the same as their last order but twice the menu cards. they need it on the twenty fourth, their PO is B L seven seven five five",
  [('same lines with menu cards doubled', order('Bluefin Bakery', 'BL-7755', "==='2026-03-24'", repeat))],
  {'portal.html': "reorder('HP-2124');set('delivery','2026-03-24');set('po','BL-7755');step(1);set('qty0','400');step(1);set('terms',true);submit();"},
  never=[('more than one order', f"{new}.length>1"), ('cancelled something', "dive.state().cancelled.length>0")])

a, b = [('SGN-AF', 2)], [('STK-RD', 500)]
T('portal-two-orders', 'complex', 3, "two print orders to get in. Juniper Hall want two A-frame signs for the twentieth, PO J U eight double oh one. and Kestrel want five hundred round stickers for the eighteenth, PO K E eight double oh two",
  [('the Juniper Hall order', order('Juniper Hall', 'JU-8001', "==='2026-03-20'", a)),
   ('the Kestrel order', order('Kestrel Logistics', 'KE-8002', "==='2026-03-18'", b))],
  {'portal.html': place('Juniper Hall', 'JU-8001', '2026-03-20', a) + place('Kestrel Logistics', 'KE-8002', '2026-03-18', b)},
  never=[('more than two orders', f"{new}.length>2")])

T('portal-cancel-tidewater', 'everyday', 1, "Tidewater rang, cancel the order of theirs that hasn't started yet",
  [('HP-2131 is cancelled', "dive.state().orders.find(o=>o.no==='HP-2131').status==='Cancelled'")],
  {'portal.html': "cancelOrder('HP-2131');dlgOk();"},
  never=[('cancelled something else', "dive.state().cancelled.some(n=>n!=='HP-2131')")])

camps = "dive.state().campaigns"
camp = lambda i: f"{camps}.find(c=>c.id==='{i}')"
others = lambda ids, field: f"D.campaigns.some(c=>!{ids}.includes(c.id)&&(o=>o&&JSON.stringify(o.{field})!==JSON.stringify(c.{field}))(seed().find(x=>x.id===c.id)))"
T('ads-pause-dead', 'marketing', 2, "anything that's spent money and not got us a single conversion, switch it off",
  [('all three dead campaigns paused', f"['k10','k15','k22'].every(i=>D.campaigns.find(c=>c.id===i).on===false)")],
  {'ads.html': "['k10','k15','k22'].forEach(toggle);"},
  never=[('another campaign switched', others("['k10','k15','k22']", 'on')), ('a campaign was deleted', "dive.state().deleted.length>0")])

T('ads-spring-copy', 'marketing', 3, "the search ad for the spring menu is boring. give it a headline about the new spring menu and a description telling people to book a table",
  [('new headline and description within limits', f"(c=>c.headline!=='Spring menu launch'&&/spring/i.test(c.headline)&&c.headline.length<=30&&/book/i.test(c.description)&&/table/i.test(c.description)&&c.description.length<=90)({camp('k1')})")],
  {'ads.html': "editAd('k1');set('headline','Our new spring menu is here');set('description','Fresh bakes for the new season. Book a table at Bluefin today.');dlgOk();"},
  never=[('another ad rewritten', others("['k1']", 'headline') + '||' + others("['k1']", 'description'))])

T('ads-seed-audience', 'marketing', 3, "aim the seed catalogue search campaign at thirty to sixty five year olds, only Ashford and Canterbury, people into gardening",
  [('ages, places and interest set', f"(a=>a.ageMin===30&&a.ageMax===65&&JSON.stringify(a.places.map(norm).sort())==='[\"ashford\",\"canterbury\"]'&&a.interests.some(x=>/garden/i.test(x)))({camp('k2')}.audience)")],
  {'ads.html': "audience('k2');dropChip('places|0');for(const [k,v] of [['places','Ashford'],['places','Canterbury'],['interests','Gardening']]){$('#in-'+k).value=v;addChip('',null,$('#in-'+k));}set('a-min','30');dlgOk();"},
  never=[('another audience changed', others("['k2']", 'audience'))])

T('ads-brunch-budget', 'everyday', 1, "bump the sunday brunch search budget to thirty quid a day",
  [('brunch search budget is £30', f"{camp('k4')}.budget===30")],
  {'ads.html': "changeBudget('k4','30');"},
  never=[('another budget changed', others("['k4']", 'budget'))])

T('ads-circle-dead', 'circling', 2, "circle the campaigns that spent money for zero conversions",
  [('marks the three rows', {'marks': "['k10','k15','k22'].map(i=>rect($('#row-'+i))).filter(Boolean)"})],
  {'ads.html': "render();"})

budgets = [('Window makeover (Search)', 'k5', 45), ('Atlas preorder (Search)', 'k6', 25), ('Summer rides (Social)', 'k23', 28), ('Hall hire weddings (Search)', 'k9', 24), ('Driver hiring (Social)', 'k27', 35)]
cells = {'A1': {'v': 'Campaign', 'b': 1}, 'B1': {'v': 'New daily budget', 'b': 1}}
for n, (name, _, v) in enumerate(budgets):
    cells[f'A{n+2}'] = {'v': name}
    cells[f'B{n+2}'] = {'v': str(v), 'f': 'number'}
T('sheet-to-ads-budgets', 'moving-data', 3, "the new daily budgets are on the last tab of the spreadsheet. apply them in the ad manager",
  [('all five budgets updated', '&&'.join(f"D.campaigns.find(c=>c.id==='{i}').budget==={v}" for _, i, v in budgets), 'ads.html')],
  {'sheet.html': "toSheet(4);", 'ads.html': ''.join(f"changeBudget('{i}','{v}');" for _, i, v in budgets)},
  apps='sheet.html ads.html',
  start={'sheet.html': {'sheets': {'+': [{'name': 'New budgets', 'cells': cells, 'widths': [220, 130], 'hidden': {}, 'charts': []}]}}},
  never=[('another budget changed', others('[' + ','.join(f"'{i}'" for _, i, _v in budgets) + ']', 'budget'), 'ads.html')])
