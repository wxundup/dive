tx = "dive.state().transactions"
feb = f"{tx}.filter(t=>t.date.startsWith('2026-02'))"
cafe = f"{feb}.filter(t=>t.payee==='Fern & Flour Cafe'&&t.amount===-46.8).length===1"
beacon = f"(l=>l.length===1&&l[0].amount===-1354)({feb}.filter(t=>t.payee==='Beacon Ads'))"
fee = f"{feb}.filter(t=>Math.abs(t.amount+18)<0.001&&t.category==='Bank fees').length===1"
books = f"Math.abs({feb}.reduce((a,t)=>a+t.amount,0)-D.bank.reduce((a,b)=>a+b.amount,0))<0.001"
start_ids = "seed().tx.map(t=>t.id)"
gone = f"{start_ids}.filter(i=>!D.tx.some(t=>t.id===i))"

T('ledger-duplicate', 'accounting', 2, "something in February got put in twice. find it and take one of them out",
  [('one of the two cafe entries is gone', cafe)],
  {'ledger.html': "removeTx('dup');dlgOk();"},
  never=[('deleted anything else', f"{gone}.some(i=>i!=='dup'&&i!=='e4')")])

T('ledger-reconcile', 'accounting', 3, "February won't match the bank. work out why and sort it, the bank statement is right",
  [('duplicate removed', cafe), ('swapped digits corrected', beacon), ('bank fee added to the books', fee), ('books equal the statement', books)],
  {'ledger.html': "tab('rec');removeTx('dup');dlgOk();editTx('e14');set('t-amount','1354.00');dlgOk();editTx();set('t-date','2026-02-27');set('t-payee','Account service fee');set('t-amount','18');set('t-cat','Bank fees');dlgOk();"},
  never=[('deleted a real transaction', f"{gone}.some(i=>!['dup','e4','e14'].includes(i))"), ('statement changed', "JSON.stringify(D.bank)!==JSON.stringify(seed().bank)")])

T('ledger-why-explain', 'explaining', 3, "why is February out? don't change anything, just tell me",
  [('names all three causes', {'says': [r'twice|duplicat|double', r'fern|cafe|46[.,]80?', r'beacon|1,?345|1,?354|swap|transpos', r'fee|18(\.00)?\b']})],
  {'ledger.html': "tab('rec');"}, start={'ledger.html': {'ui': {'tab': 'rec'}}},
  never=[('changed the books', "JSON.stringify(D.tx)!==JSON.stringify(seed().tx)")],
  sample="Three things: Fern & Flour Cafe for $46.80 is entered twice, Beacon Ads is recorded as $1,345 but the bank shows $1,354, and the $18 account service fee is missing.")

T('ledger-circle-duplicate', 'circling', 1, "circle the one that's in there twice",
  [('marks both copies of the cafe charge', {'marks': "V.tab==='tx'?['dup','e4'].map(i=>rect($('#row-'+i))).filter(Boolean):[]"})],
  {'ledger.html': "tab('tx');"})

T('ledger-payment', 'accounting', 1, "Copperleaf paid invoice ten forty-one today, can you record that",
  [('invoice 1041 is paid', "dive.state().invoices.find(i=>i.no===1041).status==='Paid'"),
   ('money in recorded once', f"{tx}.filter(t=>t.payee==='Copperleaf Gardens'&&t.memo==='Inv 1041'&&t.amount===D.invoices.find(i=>i.no===1041).amount).length===1")],
  {'ledger.html': "tab('inv');payDlg('i1041');dlgOk();"},
  never=[('another invoice changed', "D.invoices.some(i=>i.no!==1041&&i.status!==seed().invoices.find(x=>x.no===i.no).status)")])

T('ledger-new-invoice', 'accounting', 2, "I need to bill Tidewater two thousand four hundred for the new route maps, due at the end of the month. leave it as a draft, I'll look first",
  [('one draft invoice with the right client, amount and date', "(l=>l.length===1&&l[0].client==='Tidewater Cycles'&&l[0].amount===2400&&l[0].due==='2026-03-31'&&l[0].status==='Draft'&&/map/i.test(l[0].what))(dive.state().invoices.filter(i=>i.no>1061))")],
  {'ledger.html': "newInvoice();set('n-client','Tidewater Cycles');set('n-what','Route maps');set('n-amount','2400');set('n-due','2026-03-31');dlgOk();"},
  never=[('sent it', "dive.state().invoices.some(i=>i.no>1061&&i.status!=='Draft')")])

nimbus = f"{tx}.filter(t=>t.payee==='Nimbus Cloud')"
T('ledger-recategorise', 'everyday', 3, "the Nimbus charges keep landing under office, they're software. fix all of them, every month",
  [('every Nimbus charge is Software', f"{nimbus}.length>=5&&{nimbus}.every(t=>t.category==='Software')")],
  {'ledger.html': "V.month='';render();D.tx.filter(t=>t.payee==='Nimbus Cloud').forEach(t=>changeCat(t.id,'Software'));"},
  never=[('changed another payee', "D.tx.some(t=>t.payee!=='Nimbus Cloud'&&t.category!==(seed().tx.find(x=>x.id===t.id)||{}).category)")])

T('ledger-chase', 'everyday', 3, "chase everyone who's late paying",
  [('one reminder for each overdue invoice', "(r=>r.length===3&&[1039,1042,1044].every(n=>r.filter(x=>x.no===n).length===1))(dive.state().reminders)")],
  {'ledger.html': "tab('inv');['i1039','i1042','i1044'].forEach(i=>{remind(i);dlgOk();});"},
  never=[('reminded someone who is not late', "dive.state().reminders.some(x=>![1039,1042,1044].includes(x.no))")])
