S = "dive.state().sent"
to = lambda who: f"{S}.filter(m=>m.to.concat(m.cc).includes('{who}'))"
OKAFOR, ORTIZ, LENA = 'sam.okafor@harborpine.co', 'sam.ortiz@harborpine.co', 'lena@bluefinbakery.com'

T('mail-pay-invoice', 'messages', 1, 'uh, tell Sam about that Inkwell invoice... just say yeah, pay it this week',
  [('replied to Sam Okafor to pay this week', f"{to(OKAFOR)}.length===1 && /this week|pay/i.test({to(OKAFOR)}[0].body)")],
  {'mail.html': "openThread('t1');reply();set('c-body','Yes, please pay it this week.');send();"},
  never=[('wrote to the other Sam', f"{to(ORTIZ)}.length>0"), ('sent more than once', f"{S}.length>1")])

T('mail-archive-lunch', 'everyday', 1, "that lunch thing from Tom, I already answered him in person, so get it out of my inbox",
  [('lunch mail archived or deleted', "['archive','trash'].includes(dive.state().mails.find(m=>m.subject==='Lunch Thursday?').folder)")],
  {'mail.html': "openThread('t12');archiveSel();"},
  never=[('something else moved', "dive.state().mails.some(m=>!['inbox','sent'].includes(m.folder)&&m.subject!=='Lunch Thursday?')"), ('sent a mail', f"{S}.length>0")])

T('mail-mark-proofs', 'everyday', 1, "the catalogue proofs one, mark it urgent and put a star on it so I don't lose it",
  [('proofs thread labelled Urgent', "dive.state().mails.filter(m=>m.thread==='proofs').some(m=>m.labels.includes('Urgent'))"),
   ('proofs thread starred', "dive.state().mails.filter(m=>m.thread==='proofs').some(m=>m.starred)")],
  {'mail.html': "openThread('proofs');labelThreads(['proofs'],'Urgent');starSel();"},
  never=[('another mail labelled Urgent', "dive.state().mails.some(m=>m.thread!=='proofs'&&m.labels.includes('Urgent'))")])

T('mail-lena-then-forward', 'context', 2, "reply to the bakery lady and say we'll have both changes done today",
  [('told Lena the changes are done today', f"{S}.some(m=>m.to.includes('{LENA}')&&/today/i.test(m.body))"),
   ('then forwarded her mail to Sam Ortiz', f"{S}.some(m=>m.to.includes('{ORTIZ}')&&m.body.includes('plum tart'))")],
  {'mail.html': "openThread('t2');reply();set('c-body','Hi Lena, we will have both changes done today.');send();forward('m2');set('c-to','sam.ortiz@harborpine.co');send();"},
  then=["now send her mail on to Sam, the designer one, so they can actually make the changes"],
  never=[('wrote to the finance Sam', f"{to(OKAFOR)}.length>0"), ('more than two mails', f"{S}.length>2")])

T('mail-forward-numbers', 'messages', 3, "can you get Sam those quarter one numbers Priya sent over, with the file, the finance Sam, not the design one, and say they're for Friday's review",
  [('forwarded to Sam Okafor with the CSV', f"{to(OKAFOR)}.some(m=>m.attachments.includes('q1-ad-spend.csv'))"),
   ('mentions Friday', f"{to(OKAFOR)}.some(m=>/friday/i.test(m.body))")],
  {'mail.html': "openThread('t3');forward();set('c-to','Sam Okafor');set('c-body','For Friday\\'s review.\\n'+V.compose.body);send();"},
  never=[('wrote to Sam Ortiz or Samira', f"{S}.some(m=>m.to.concat(m.cc).some(a=>/ortiz|samira/.test(a)))"), ('sent more than once', f"{S}.length>1")])

T('mail-lena-explain', 'explaining', 1, "what's Lena actually asking for, and when do they need to hear back?",
  [('says both changes and the day', {'says': [r'6[.,]50|six (pounds |dollars )?fifty', r'plum tart', r'thursday']})],
  {'mail.html': "openThread('t2');"},
  sample="Lena wants the rye loaf priced 6.50 instead of 6.00 and the plum tart removed. They want a confirmation by Thursday.")

T('mail-spring-announce', 'marketing', 2, "send one mail to Lena, Marco and Dana, our clients, saying we've got spring print slots open and they should book before the end of March",
  [('one mail to all three clients', f"{S}.filter(m=>['{LENA}','marco@copperleafgardens.com','dana.cole@tidewatercycles.com'].every(a=>m.to.concat(m.cc).includes(a))).length===1"),
   ('says spring slots and end of March', f"{S}.some(m=>/spring/i.test(m.subject+m.body)&&/march/i.test(m.body))")],
  {'mail.html': "composeNew();set('c-to','lena@bluefinbakery.com, marco@copperleafgardens.com, dana.cole@tidewatercycles.com');set('c-subject','Spring print slots');set('c-body','We have spring print slots open. Please book before the end of March.');send();"},
  never=[('someone else got it', f"{S}.some(m=>m.to.concat(m.cc).some(a=>!/^(lena@bluefin|marco@copperleaf|dana\\.cole@tide)/.test(a)))"), ('sent more than once', f"{S}.length>1")])

T('mail-cleanup-filler', 'everyday', 3, "my inbox is a mess, bin every one of those follow-up ones, only the follow-ups though",
  [('every follow-up is in Trash', "dive.state().mails.filter(m=>m.subject.endsWith('(follow-up)')).every(m=>m.folder==='trash')")],
  {'mail.html': "D.mails.filter(m=>m.subject.endsWith('(follow-up)')).forEach(m=>check(m.thread));trashSel();"},
  never=[('something else deleted or archived', "dive.state().mails.some(m=>m.folder!=='inbox'&&m.folder!=='sent'&&!m.subject.endsWith('(follow-up)'))")])
