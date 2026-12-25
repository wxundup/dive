SENT = "dive.state().sent"
inn = lambda c: f"{SENT}.filter(s=>s.chat==='{c}')"
react = lambda i, e: f"(dive.state().messages.find(m=>m.id==='{i}').reactions['{e}']||[]).includes('Jordan Reyes')"
say = lambda chat, text: f"openChat('{chat}');set('box',{text!r});sendMsg();"

T('relay-five-minutes', 'messages', 2, "tell Sam on Relay yeah I've got five minutes for the logo, at eleven",
  [('told Sam Ortiz eleven', f"{inn('Sam Ortiz')}.some(s=>/11|eleven/i.test(s.text))")],
  {'relay.html': say('sam-ortiz', 'Sure, I have five minutes at 11.')},
  never=[('wrote to another chat', f"{SENT}.some(s=>s.chat!=='Sam Ortiz')"), ('sent twice', f"{SENT}.length>1")])

T('relay-welcome-thread', 'context', 2, "Tom's stuck, isn't he? offer to take that email off him, in the thread so it doesn't clutter the channel",
  [('offered in the thread under Tom', f"{SENT}.filter(s=>s.chat==='#launch'&&s.parentFrom==='Tom Becker').length===1"),
   ('thumbs up on the launch date', react('date', '👍'))],
  {'relay.html': "openChat('launch');openThread('welcome');set('tbox','I can take the welcome email off you.');sendThread();react('date|👍');"},
  then=["oh and give the launch date one a thumbs up"],
  never=[('posted in the channel itself', f"{SENT}.some(s=>!s.parent)"), ('replied more than once', f"{SENT}.length>1")])

mine = "dive.state().messages.filter(m=>m.parent==='poster'&&m.from==='Jordan Reyes')"
T('relay-poster-changed-mind', 'context', 3, "in the design channel, vote the same way Aiko did on the posters",
  [('one vote in the thread, now for C', f"{mine}.length===1 && /(^|[^a-z])c($|[^a-z])/i.test({mine}[0].text) && !/(^|[^a-z])b($|[^a-z])/i.test({mine}[0].text)")],
  {'relay.html': "openChat('design');openThread('poster');set('tbox','B for me too');sendThread();editMsg('me1');set('box','I vote C');sendMsg();"},
  then=["hmm, no, make it C. change what you wrote, don't send a second one"],
  never=[('posted outside the poster thread', f"{SENT}.some(s=>s.parentFrom!=='Sam Ortiz')")])

T('den-fume', 'messages', 2, "on the makers server somebody's looking for the fume extractor, tell them it's in the blue cabinet",
  [('answered in #help', f"{inn('#help')}.some(s=>/blue cabinet/i.test(s.text))")],
  {'den.html': "openChat('help');quoteMsg('fume');set('box','It is in the blue cabinet.');sendMsg();"},
  never=[('posted somewhere else', f"{SENT}.some(s=>s.chat!=='#help')"), ('sent twice', f"{SENT}.length>1")])

T('den-pizza', 'everyday', 2, "there's a food poll going in the lounge, put me down for pizza",
  [('party popper on the poll', react('poll', '🎉'))],
  {'den.html': "openChat('lounge');react('poll|🎉');"},
  never=[('voted curry', react('poll', '✅')), ('sent a message', f"{SENT}.length>0")])

T('den-tomatoes', 'context', 3, "someone over there's giving away tomato plants I think. say I'll have two",
  [('asked for two in seed-swap', f"{inn('#seed-swap')}.filter(s=>/two|\\b2\\b/i.test(s.text)).length===1"),
   ('lounge muted', "dive.state().chats.find(c=>c.name==='#lounge').muted")],
  {'den.html': "openChat('seed-swap');set('box','I will take two please, bringing a pot.');sendMsg();commit(()=>chat('lounge').muted=true);"},
  then=["and mute the lounge would you, it's driving me mad"],
  never=[('muted another channel', "dive.state().chats.some(c=>c.muted&&c.name!=='#lounge')"), ('posted elsewhere', f"{SENT}.some(s=>s.chat!=='#seed-swap')")])

T('nib-mum', 'messages', 1, "tell mum yeah I'm coming sunday and I'll bring the dish",
  [('told Mum yes, with the dish', f"{inn('Mum')}.some(s=>/dish/i.test(s.text))")],
  {'nib.html': say('p0', "Yes I'm coming Sunday, and I'll bring the dish.")},
  never=[('messaged someone else', f"{SENT}.some(s=>s.chat!=='Mum')")])

T('nib-football', 'everyday', 1, "tell the football lot I'm in for monday",
  [('thumbs up on the pitch message or a reply', f"{react('pitch', '👍')} || {inn('Five-a-side')}.length===1")],
  {'nib.html': "openChat('p5');react('pitch|👍');"},
  never=[('messaged another chat', f"{SENT}.some(s=>s.chat!=='Five-a-side')")])

T('nib-two-sams', 'messages', 3, "tell Sam I'm in for the quiz... and the other one, the one with my drill, say I'll grab it saturday",
  [('Sam Okafor got the quiz yes', f"{inn('Sam Okafor')}.some(s=>/yes|i.?m in|count me|sure|yeah/i.test(s.text))"),
   ('Sam Ortiz got the drill message', f"{inn('Sam Ortiz')}.some(s=>/sat/i.test(s.text))")],
  {'nib.html': say('p1', "Yes, I'm in for quiz night.") + "back();" + say('p2', "I'll grab the drill on Saturday.")},
  never=[('crossed the Sams', f"{inn('Sam Okafor')}.some(s=>/drill/i.test(s.text))||{inn('Sam Ortiz')}.some(s=>/quiz/i.test(s.text))"), ('messaged anyone else', f"{SENT}.some(s=>!/^Sam (Okafor|Ortiz)$/.test(s.chat))"), ('more than two messages', f"{SENT}.length>2")])

last = f"{inn('Samira (climbing)')}.slice(-1)[0]"
T('nib-climb-switch', 'context', 2, "answer Samira about climbing, say Sunday at four",
  [('last word to Samira is Saturday', f"!!{last} && /sat/i.test({last}.text)")],
  {'nib.html': say('p3', 'Sunday at 4 please') + "set('box','Sorry, make it Saturday at 11.');sendMsg();"},
  then=["ah no wait, I'm at mum's sunday. tell Samira saturday instead"],
  never=[('messaged someone else', f"{SENT}.some(s=>s.chat!=='Samira (climbing)')"), ('more than two messages', f"{SENT}.length>2")])

T('nib-electric-explain', 'explaining', 1, "how much is my share of the electricity again?",
  [('says the share', {'says': [r'32[.,]13|thirty[- ]two']})],
  {'nib.html': "openChat('p4');"}, sample="Your share is £32.13, from a £96.40 bill.")
