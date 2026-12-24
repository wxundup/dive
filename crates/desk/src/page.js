// Runs beside a page, in a world of its own that the page cannot see or change. It says what is on the page in words, in reading order, with a number on
// everything that can be used, and finds these things again by their number.
(() => {
  if (globalThis.dive) return;
  const numbers = new WeakMap(), things = [null];
  let changed = performance.now(), waiting = 0;
  // Many pages build their buttons anew at every click. What has the same kind and name in the same row then keeps its number, so that a number stays good for as long as the thing is there
  const kinds = [null], alike = new Map(), there = n => { const e = things[n].deref(); return !!e?.isConnected; };
  const kind = (e, r, said) => { if (!said) return ''; const row = e.closest('li,tr,article,[role=listitem],[role=row]'); return `${r}|${said}|${row && row !== e ? tidy(row.textContent.slice(0, 300)) : ''}`; };
  const note = (n, k) => {
    if (kinds[n] === k) return;
    const old = alike.get(kinds[n]); if (old) { old.delete(n); if (!old.size) alike.delete(kinds[n]); }
    kinds[n] = k; if (k) (alike.get(k) || alike.set(k, new Set()).get(k)).add(n);
  };
  const number = (e, r = role(e) || 'item', said = name(e)) => {
    let n = numbers.get(e); const k = kind(e, r, said);
    if (!n) {
      n = [...alike.get(k) || []].find(n => !there(n));
      if (n) things[n] = new WeakRef(e); else { n = things.length; things.push(new WeakRef(e)); kinds.push(''); }
      numbers.set(e, n);
    }
    note(n, k);
    return n + (globalThis.dive?.base || 0);
  };
  // short messages such as "Saved" are often gone again before anybody reads the page
  const SAYS = '[role=status],[role=alert],[aria-live=polite],[aria-live=assertive],output,[class*=toast i],[class*=snackbar i]', said = new Map(), when = new WeakMap();
  const watch = new MutationObserver(all => {
    changed = performance.now();
    for (const m of all.slice(0, 60)) {
      if (m.type === 'attributes') continue;
      for (const n of m.type === 'childList' ? [...m.addedNodes].slice(0, 8) : [m.target]) {
        const e = n.nodeType === 1 ? n : n.parentElement, it = e && (e.closest(SAYS) || n.nodeType === 1 && e.childElementCount < 12 && e.querySelector(SAYS));
        const words = it && tidy(it.innerText);
        if (words && words.length <= 300) { said.delete(it); said.set(it, words); when.set(it, performance.now()); if (said.size > 5) said.delete(said.keys().next().value); }
      }
    }
  });
  const observe = root => watch.observe(root, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['class', 'style', 'hidden', 'open', 'disabled', 'aria-expanded', 'aria-selected', 'aria-checked', 'value'] });
  const tidy = s => (s || '').replace(/[\s\u200b\u200e\u200f\ufeff]+/g, ' ').trim();
  const cut = (s, n) => s.length > n ? s.slice(0, n - 1).trimEnd() + '…' : s;
  const quote = s => '"' + s.replace(/"/g, "'") + '"';

  const ROLES = { button: 'button', link: 'link', checkbox: 'checkbox', switch: 'switch', radio: 'radio', tab: 'tab', menuitem: 'menu item', menuitemcheckbox: 'menu item', menuitemradio: 'menu item', option: 'option', combobox: 'choice', listbox: 'list', textbox: 'field', searchbox: 'field',
    slider: 'slider', spinbutton: 'field', treeitem: 'tree item', gridcell: 'cell', row: 'row' };
  const styleOf = e => (e.ownerDocument.defaultView || globalThis).getComputedStyle(e);
  function role(e) {
    const own = (e.getAttribute('role') || '').split(' ')[0];
    if (own === 'textbox' || own === 'searchbox' || own === 'combobox' && e.matches('input,textarea')) return 'field';
    if (own in ROLES && !(own === 'row' || own === 'gridcell' || own === 'listbox')) return ROLES[own];
    const t = e.localName;
    if (t === 'button' || t === 'summary') return 'button';
    if (t === 'a') return e.hasAttribute('href') || e.onclick ? 'link' : '';
    if (t === 'select') return e.multiple ? 'list' : 'choice';
    if (t === 'textarea') return 'field';
    if (t === 'input') return { checkbox: 'checkbox', radio: 'radio', range: 'slider', button: 'button', submit: 'button', reset: 'button', image: 'button', file: 'file', hidden: '', color: 'color' }[e.type] ?? 'field';
    if (t === 'canvas') return 'canvas';
    if (t === 'video' || t === 'audio') return t;
    if (e.isContentEditable && !e.parentElement?.isContentEditable) return 'field';
    return '';
  }
  // something that only a script made clickable
  function loose(e, s) {
    if (e.matches('html,body,label,svg *,option,thead,tbody,table')) return false;
    if (e.hasAttribute('onclick') || e.draggable === true && !e.matches('a,img')) return true;
    if (e.tabIndex >= 0 && e.hasAttribute('tabindex') && !e.matches('main,section,article,nav,aside,dialog,[role=dialog],[role=grid],[role=main],[role=listbox],[role=tabpanel],[role=log]')) return true;
    if (s.cursor === 'grab' && !e.querySelector('canvas,iframe,video') && !e.matches('canvas,iframe,video')) { const n = e.textContent.trim().length; if (n && n < 200 && (!e.parentElement || styleOf(e.parentElement).cursor !== 'grab')) return true; }
    return s.cursor === 'pointer' ? !e.parentElement || styleOf(e.parentElement).cursor !== 'pointer' : lights(e);
  }
  // what a page lights up under the mouse is there to be clicked, such as a row in a list of mails. Not a frame around links and buttons, which are named themselves
  let lit = new WeakSet(), litAt = -1;
  function lights(e) {
    if (e.ownerDocument !== document) return false;
    if (litAt !== changed) {
      litAt = changed; lit = new WeakSet(); const all = new Set();
      const rules = list => { for (const r of list) { if (r.selectorText?.includes(':hover')) for (const s of r.selectorText.split(/,(?![^(]*\))/)) { const m = /^(.*?[^\s>+~]*):hover([^\s>+~]*)/.exec(s.trim()); if (m) all.add(m[1] + m[2]); } else if (r.cssRules?.length && !r.selectorText) rules(r.cssRules); if (all.size > 300) return; } };
      for (const s of document.styleSheets) try { rules(s.cssRules); } catch {}
      for (const s of all) if (/[\w\])]$/.test(s) && !/(?:^|[\s>+~])(?:a|button|input|select|textarea|svg|path|img|html|body|ul|ol|nav|p)[^\s>+~]*$/i.test(s)) try { document.querySelectorAll(s).forEach(x => lit.add(x)); } catch {}
    }
    if (!lit.has(e) || !e.matches('div,li,tr,article,span,td,section')) return false;
    const b = e.getBoundingClientRect();
    return b.width * b.height < innerWidth * innerHeight / 3 && !!words(e) && ![...e.querySelectorAll('a[href],button,summary,[role=button],[role=link]')].some(x => words(x));
  }
  const words = e => tidy(e.innerText ?? e.textContent);
  function name(e) {
    const by = e.getAttribute('aria-labelledby');
    if (by) { const t = tidy(by.split(/\s+/).map(i => e.getRootNode().getElementById?.(i)?.textContent || '').join(' ')); if (t) return t; }
    const own = tidy(e.getAttribute('aria-label')); if (own) return own;
    if (e.labels?.length) { const t = tidy([...e.labels].map(l => { const c = l.cloneNode(true); c.querySelectorAll('select,textarea,input').forEach(x => x.remove()); return c.textContent; }).join(' ')); if (t) return t; }
    if (e.matches('input[type=submit],input[type=button],input[type=reset]')) return tidy(e.value) || (e.type === 'submit' ? 'Submit' : '');
    if (!e.matches('input,textarea,select,canvas') && !(e.isContentEditable)) { const t = words(e); if (t) return t; const pic = e.querySelector('img[alt],svg[aria-label],svg title,[title],[aria-label]'); if (pic) { const p = tidy(pic.getAttribute('alt') || pic.getAttribute('aria-label') || pic.getAttribute('title') || pic.textContent); if (p) return p; } }
    const more = tidy(e.getAttribute('placeholder') || e.getAttribute('title') || e.getAttribute('alt') || e.getAttribute('data-placeholder') || e.getAttribute('aria-placeholder')); if (more) return more;
    if (e.matches('input,textarea,select')) { // the words just before it
      const before = e.previousElementSibling && !e.previousElementSibling.matches('input,select,textarea,button') ? words(e.previousElementSibling) : '';
      const above = e.closest('td')?.previousElementSibling; const t = before || (above ? words(above) : '') || tidy(e.parentElement?.firstChild?.nodeType === 3 ? e.parentElement.firstChild.data : ''); if (t && t.length < 60) return t;
      return tidy(e.name || e.id);
    }
    const icon = e.getAttribute('data-testid') || e.getAttribute('data-icon') || e.querySelector?.('[data-icon]')?.getAttribute('data-icon') || (/(?:^|[\s-])(?:fa|icon|bi|mdi|ti|lucide)-([a-z][a-z-]{2,20})/i.exec([e, ...e.querySelectorAll?.('i,svg,span') || []].map(x => x.getAttribute('class') || '').join(' ')) || [])[1] || e.querySelector?.('use')?.getAttribute('href')?.split('#')[1];
    if (icon) return tidy(icon.replace(/[-_]+/g, ' '));
    return e.localName === 'a' ? tidy((e.getAttribute('href') || '').split(/[/?#]/).filter(Boolean).pop()) : tidy(e.id?.length < 30 ? e.id?.replace(/[-_]+/g, ' ') : '');
  }
  const value = e => e.localName === 'select' ? [...e.selectedOptions].map(o => tidy(o.textContent)).join(', ') : e.type === 'password' ? (e.value ? 'hidden' : '') : tidy(e.isContentEditable || role(e) === 'choice' && !('value' in e) ? e.innerText : e.value ?? e.getAttribute('aria-valuetext') ?? e.getAttribute('aria-valuenow') ?? '');
  function state(e, r) {
    const out = [], on = x => x === 'true' || x === true;
    if (r === 'field' || r === 'choice' || r === 'slider' || r === 'color') { const v = value(e); out.push(e.type === 'password' ? 'password' : '= ' + quote(cut(v, 300))); if (r === 'slider') out.push(`(${e.min || e.ariaValueMin || 0} to ${e.max || e.ariaValueMax || 100})`); }
    if (r === 'field' && e.maxLength > 0) out.push(`(at most ${e.maxLength} characters)`);
    if (r === 'choice' && e.localName === 'select' && e.options.length <= 12) out.push('of ' + [...e.options].map(o => tidy(o.textContent)).join(' / '));
    if (r === 'checkbox' || r === 'switch' || r === 'radio') out.push(e.checked ?? on(e.ariaChecked) ? 'on' : 'off');
    else if (e.ariaPressed) out.push(on(e.ariaPressed) ? 'on' : 'off');
    if (on(e.ariaSelected) || e.ariaCurrent && e.ariaCurrent !== 'false') out.push('selected');
    if (e.ariaExpanded && r !== 'field') out.push(on(e.ariaExpanded) ? 'open' : 'closed');
    if (e.disabled || on(e.ariaDisabled)) out.push('disabled');
    if (e.required && !e.value && r === 'field') out.push('needed');
    if (e.ariaInvalid && e.ariaInvalid !== 'false' || e.matches?.(':user-invalid')) out.push('not accepted');
    if (e === e.getRootNode().activeElement && r === 'field') out.push('has the cursor');
    if (r === 'canvas') out.push(`${e.clientWidth}x${e.clientHeight}, only a picture shows what is in it`);
    return out.length ? ' ' + out.join(' ') : '';
  }
  const kids = e => e.shadowRoot ? [...e.shadowRoot.childNodes] : e.localName === 'slot' && e.assignedNodes().length ? e.assignedNodes() : [...e.childNodes];
  const SKIP = 'script,style,noscript,template,head,meta,link,br,hr,datalist,colgroup';
  const BLOCK = /^(block|flex|grid|table|list-item|table-row|table-row-group|table-header-group|flow-root)$/;
  const used = new Set();

  function lines(top) {
    const out = []; let line = '', y = 0, seen = false;
    const flush = () => { const t = line.replace(/ +/g, ' ').replace(/(^[ |]+)|([ |]+$)/g, m => /\S/.test(m.replace(/\|/g, '')) ? m : '').trim(); if (t) out.push({ t, y, seen }); line = ''; seen = false; };
    const put = (t, e) => { const b = e.getBoundingClientRect(); if (!line.trim()) y = b.top; const w = e.ownerDocument.defaultView; if (b.bottom > 0 && b.top < w.innerHeight) seen = true; line += t; };
    (function walk(n, within, pre) {
      if (n.nodeType === 3) { const t = tidy(n.data); if (t && within) put((/^\s/.test(n.data) ? ' ' : '') + t + (/\s$/.test(n.data) ? ' ' : ''), n.parentElement || within); return; }
      if (n.nodeType !== 1 || n.matches(SKIP)) { if (n.localName === 'br') flush(); return; }
      const s = styleOf(n);
      if (s.display === 'none' || n.getAttribute('aria-hidden') === 'true' && !n.contains(n.getRootNode().activeElement) && !n.matches('button,a,input')) return;
      const hidden = s.visibility !== 'visible' || +s.opacity === 0;
      const b = n.getBoundingClientRect();
      if (s.overflow !== 'visible' && (b.width < 2 || b.height < 2) && s.position === 'absolute') return; // only for screen readers, said by the name already
      const block = BLOCK.test(s.display), cell = /^table-cell$/.test(s.display) || n.matches('[role=gridcell],[role=cell],[role=columnheader]');
      if (block && !cell) flush();
      const r = hidden && !(n.type === 'checkbox' || n.type === 'radio' || n.type === 'file') ? '' : role(n) || (!hidden && loose(n, s) ? 'item' : '');
      if (r && (b.width > 1 && b.height > 1 || n.type === 'file' || n.type === 'checkbox' || n.type === 'radio')) {
        const called = name(n), id = number(n, r, called); used.add(id);
        const deep = n.matches('tr,[role=row]') && r === 'item' || r !== 'field' && r !== 'choice' && r !== 'list' && n.querySelector('a[href],button,input,select,textarea,[role=button],[role=checkbox],[role=link],[contenteditable=true],[onclick]');
        if (deep) put(` [${id} ${r}${state(n, r)}] `, n);
        else {
          put(` [${id} ${r}${(x => x ? ' ' + quote(cut(x, r === 'item' || r === 'row' || r === 'option' ? 200 : 100)) : '')(called)}${state(n, r)}] `, n);
          if (r === 'list') for (const o of n.options || []) put(` ${o.selected ? '*' : ''}${tidy(o.textContent)};`, n);
          if (block && !cell) flush();
          return;
        }
      } else if (hidden) { for (const k of kids(n)) if (k.nodeType === 1) walk(k, n, pre); return; }
      if (/^h[1-6]$/.test(n.localName) || n.getAttribute('role') === 'heading') put('# ', n);
      else if (n.localName === 'li' || n.getAttribute('role') === 'listitem') put('- ', n);
      else if (n.localName === 'img' || n.localName === 'svg') { const t = tidy(n.getAttribute('alt') || n.getAttribute('aria-label')); if (t && b.width > 24) put(` (picture ${quote(cut(t, 80))}) `, n); return; }
      else if (n.localName === 'iframe' || n.localName === 'frame') {
        let inner = null; try { inner = n.contentDocument; } catch {}
        flush();
        if (inner?.body) { put(`(part of the page ${quote(tidy(n.title || n.name))})`, n); flush(); walk(inner.body, inner.body, pre); flush(); }
        else if (b.width > 30 && b.height > 30) { put(`(part of the page from ${(() => { try { return new URL(n.src).host; } catch { return 'elsewhere'; } })()} ${quote(tidy(n.title || n.name))}: frame ${number(n)})`, n); flush(); }
        return;
      }
      if (n.matches('dialog[open],[role=dialog],[role=alertdialog]')) { put(`(dialog ${quote(cut(name(n).split(/(?<=[.!?])\s/)[0], 60))})`, n); flush(); }
      const said = n.localName === 'label' && n.control && shown(n.control) && !n.control.matches('button') && words(n).length < 90; // the control says it
      for (const k of kids(n)) if (!said || k.nodeType === 1) walk(k, n, pre);
      if (cell) line += ' | ';
      if (block && !cell) flush();
      else if (s.display === 'inline-block' || s.display === 'inline-flex') line += ' ';
    })(top, top, false);
    flush();
    const once = []; // the same line several times in a row is one line with their number
    for (const l of out) { const last = once.at(-1); if (last?.t === l.t) { last.times++; last.seen ||= l.seen; } else once.push({ ...l, times: 1 }); }
    return once.map(l => l.times > 1 ? { ...l, t: `${l.t} (${l.times} times)` } : l);
  }
  const shown = e => { const b = e.getBoundingClientRect(), s = styleOf(e); return b.width > 1 && b.height > 1 && s.visibility === 'visible' && s.display !== 'none'; };
  function modal() {
    const all = [...document.querySelectorAll('dialog[open],[role=dialog],[role=alertdialog],[aria-modal=true]')].filter(shown);
    return all.filter(e => e.matches('dialog:modal,[aria-modal=true],[role=alertdialog]')).pop();
  }
  const find = n => {
    const i = n % 10000; let e = things[i]?.deref(); if (e?.isConnected) return e;
    if (!kinds[i]) return null;
    lines(modal() || document.body || document.documentElement); e = things[i].deref(); // built anew: it gets its number back there
    return e?.isConnected ? e : null;
  };
  // where a thing is in the window of the whole page, frames of the same site included
  function box(e) {
    const b = e.getBoundingClientRect(); let x = b.left, y = b.top, w = e.ownerDocument.defaultView;
    while (w && w !== globalThis && w.frameElement) { const f = w.frameElement, p = f.getBoundingClientRect(); x += p.left + f.clientLeft; y += p.top + f.clientTop; w = w.parent; }
    return { x, y, w: b.width, h: b.height };
  }
  const who = e => { if (!e) return null; const r = role(e) || 'item'; return { role: r, name: cut(name(e), 100), n: number(e), tag: e.localName, type: e.type || '', password: e.type === 'password', disabled: !!e.disabled || e.ariaDisabled === 'true', edit: !!e.isContentEditable || e.matches('textarea') || r === 'field',
    many: e.matches('textarea') || !!e.isContentEditable, value: r === 'field' || r === 'choice' ? cut(value(e), 400) : '', form: button(e), with: beside(e), href: e.localName === 'a' ? e.href : '' }; };
  // what is filled in beside a button, for whoever has to say yes to it
  function beside(e) {
    if (!e.matches('button,input[type=submit],[role=button],textarea,input')) return '';
    const box = e.form || e.closest('form,dialog,[role=dialog],section,fieldset,article,tr'); if (!box) return '';
    return cut([...box.querySelectorAll('input,textarea,select,[contenteditable=true]')].filter(f => shown(f) && !/^(password|hidden|submit|button|search)$/.test(f.type || '')).slice(0, 8).map(f => [name(f), /^(checkbox|radio)$/.test(f.type) ? f.checked ? 'on' : '' : value(f)]).filter(x => x[1]).map(x => `${cut(x[0], 40)}: ${cut(x[1], 200)}`).join('\n'), 900);
  }
  // what Enter would press here
  function button(e) {
    const f = e.form || e.closest?.('form'); const b = f?.querySelector('button[type=submit],input[type=submit],button:not([type])');
    if (b) return cut(name(b), 60);
    if (!(e.matches('textarea') || e.isContentEditable)) return '';
    for (let p = e.parentElement, i = 0; p && i < 6; p = p.parentElement, i++) { const s = [...p.querySelectorAll('button,[role=button]')].map(x => name(x)).find(x => /^(send|post|reply|comment|submit|publish)\b/i.test(x)); if (s) return cut(s, 60); }
    return '';
  }
  const target = e => e.type === 'checkbox' || e.type === 'radio' || e.type === 'file' ? (shown(e) ? e : e.labels?.[0] && shown(e.labels[0]) ? e.labels[0] : e) : e;
  const tell = (e, ...kinds) => kinds.forEach(k => e.dispatchEvent(new (k === 'input' ? InputEvent : Event)(k, { bubbles: true })));

  globalThis.dive = {
    base: 0, // where the numbers of this frame begin
    read(base = 0) {
      this.base = base;
      const m = modal(), root = m || document.body || document.documentElement;
      const all = root ? lines(root) : [];
      const doc = document.scrollingElement || document.documentElement;
      return { title: document.title, url: location.href, lines: all, modal: !!m, ready: document.readyState, scroll: [Math.round(doc.scrollTop), doc.scrollHeight, innerHeight], signed: /\b(?:sign|log) ?out\b|\babmelden\b|\bdéconnexion\b|\bcerrar sesión\b/i.test(document.body?.innerText.slice(0, 200000) || '') || /^(?:mail|outlook|webmail)\./.test(location.host) };
    },
    // where to press it, after bringing it into view
    spot(n, still) {
      const real = find(n); if (!real) return { gone: true };
      const e = target(real); let b = box(e);
      const W = innerWidth, H = innerHeight, cx = b.x + b.w / 2, cy = b.y + b.h / 2;
      if (!still && (cx < 0 || cy < 0 || cx > W || cy > H || hidden(e, cx, cy))) { e.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' }); b = box(e); }
      let x = b.x + b.w / 2, y = b.y + b.h / 2;
      if (e.localName === 'a' && e.getClientRects().length > 1) { const r = e.getClientRects()[0]; x += r.left + r.width / 2 - (e.getBoundingClientRect().left + b.w / 2); y += r.top + r.height / 2 - (e.getBoundingClientRect().top + b.h / 2); }
      let over = hidden(e, x, y);
      if (over) for (const [i, j] of [[.2, .5], [.8, .5], [.5, .2], [.5, .8], [.1, .1]]) if (!hidden(e, b.x + b.w * i, b.y + b.h * j)) { x = b.x + b.w * i; y = b.y + b.h * j; over = null; break; }
      return { ...who(real), x, y, left: b.x, top: b.y, width: b.w, height: b.h, over: over ? cut(name(over) || over.localName, 60) : '' };
    },
    hit(x, y) { let e = document.elementFromPoint(x, y); while (e?.shadowRoot?.elementFromPoint(x, y) && e.shadowRoot.elementFromPoint(x, y) !== e) e = e.shadowRoot.elementFromPoint(x, y); if (!e) return null; let up = e; for (let i = 0; up && i < 6; i++, up = up.parentElement) if (role(up) || loose(up, styleOf(up))) return who(up); return { ...who(e), role: 'place', name: '' }; },
    cursor() { let e = document.activeElement; while (e?.shadowRoot?.activeElement) e = e.shadowRoot.activeElement; try { while (e?.contentDocument?.activeElement) e = e.contentDocument.activeElement; } catch {} return e && e !== document.body ? who(e) : null; },
    // puts the cursor in and marks what is there, so that typing replaces it, or puts it at the end
    enter(n, all) {
      const e = n ? find(n) : document.activeElement; if (!e) return false;
      e.focus({ preventScroll: true });
      if (e.matches('input,textarea')) { try { all ? e.select() : e.setSelectionRange(e.value.length, e.value.length); } catch {} return true; }
      const w = e.ownerDocument.defaultView, s = w.getSelection(), r = e.ownerDocument.createRange(); r.selectNodeContents(e); if (!all) r.collapse(false); s.removeAllRanges(); s.addRange(r); return true;
    },
    // values that no typing gets into: dates, colors, sliders
    put(n, v) {
      const e = find(n); if (!e) return { gone: true };
      if (e.matches('input')) { Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, v); tell(e, 'input', 'change'); return { value: e.value }; }
      return { no: true };
    },
    choose(n, want) {
      const e = find(n); if (!e) return { gone: true }; if (e.localName !== 'select') return { no: true };
      const low = s => tidy(s).toLowerCase(), all = [...e.options], w = low(want);
      const o = all.find(o => low(o.textContent) === w) || all.find(o => low(o.value) === w) || (h => h.length === 1 ? h[0] : null)(all.filter(o => low(o.textContent).includes(w)));
      if (!o) return { options: all.slice(0, 60).map(o => tidy(o.textContent)) };
      if (e.multiple) o.selected = !o.selected; else Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(e, o.value), e.selectedIndex = o.index;
      tell(e, 'input', 'change'); return { value: value(e) };
    },
    quiet() { return [Math.round(performance.now() - changed), document.readyState]; },
    // what the page says without its figures, which may count on all the time
    // the last message that came since then, but not that something is still going on. at: performance.now()
    heard(at) { const last = [...said].filter(([e, w]) => (when.get(e) || 0) > at && !/^(?:\w+ing\b|please wait)|\d ?%|(?:…|\.\.\.)$/i.test(w)).pop(); return last ? last[1] : ''; },
    clock() { return performance.now(); },
    passed() { // what was said since the last time, and whether it is still there
      const all = new Map([...said].map(([e, w]) => [w, e.isConnected && e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && tidy(e.innerText).includes(w)]));
      said.clear();
      return [...all];
    },
    shape() { return lines(document.body || document.documentElement).map(l => l.t.replace(/\d+/g, '')).join('\n').slice(0, 20000); },
    // what these words stand on, for a thing without a number of its own. When they are there several times: each with what is around it
    // what has these words on it and can be dragged
    grab(text) { return this.said(text).map(h => h[0]).filter(n => { const e = find(n); return e && (e.draggable && !e.matches('a,img') || /^(grab|move)$/.test(styleOf(e).cursor)); }); },
    said(text) {
      const low = tidy(text).toLowerCase(), hits = new Map(), root = modal() || document.body; if (low.length < 2 || !root) return [];
      const take = is => {
        const all = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
        for (let t; hits.size < 6 && (t = all.nextNode());) {
          if (!t.data.trim()) continue;
          for (let e = t.parentElement, i = 0; e && e !== root && i < 3; i++, e = e.parentElement) {
            if (!is(tidy(e.textContent).toLowerCase())) continue;
            if (!shown(e) || e.matches('option,script,style')) break;
            let on = e; for (let up = e, j = 0; up && up !== root && j < 6; j++, up = up.parentElement) if (role(up) || loose(up, styleOf(up))) { on = up; break; }
            if (!hits.has(on)) hits.set(on, cut(words(on).length > low.length + 2 ? words(on) : words(on.closest('li,tr,article,[role=listitem],[role=row],[role=option]') || on.parentElement || on), 90));
            break;
          }
        }
      };
      take(t => t === low); if (!hits.size) take(t => t.length < 300 && t.includes(low));
      return [...hits].map(([e, at]) => [number(e), at]);
    },
    // whether these words are to be seen, or the thing with that number, and the figure that stands with it
    seen(n, text) {
      const e = n && find(n), low = tidy(text).toLowerCase(); let said = null, rest = '';
      if (n) { if (e && shown(e) && !e.disabled && e.ariaDisabled !== 'true') said = rest = tidy(name(e) + ' ' + value(e)); }
      else {
        const all = lines(document.body || document.documentElement).map(l => l.t.replace(/\[\d+ ([a-z ]+?)(?= "|\]| [a-z=])/g, '[$1')), i = all.findIndex(l => l.toLowerCase().includes(low));
        if (i >= 0) { said = all[i]; const at = said.toLowerCase().indexOf(low); rest = said.slice(at + low.length) + ' \n ' + (all[i + 1] || '') + ' \n ' + said.slice(0, at); }
        else if (tidy(document.body?.innerText).toLowerCase().includes(low)) said = text;
      }
      const m = /[-−]?\d[\d.,]*/.exec(rest); let v = m && m[0].replace('−', '-').replace(/[.,]+$/, '');
      if (v) v = /,\d{1,2}$/.test(v) && !/,\d{3}/.test(v) ? v.replace(/\./g, '').replace(',', '.') : v.replace(/,/g, '');
      return { there: said !== null, text: said, number: v && isFinite(+v) ? +v : null };
    },
    over(n, x, y) { const e = find(n), t = e && hidden(e, x, y); return t ? cut(name(t) || t.localName, 60) : ''; },
    size() { return [innerWidth, innerHeight]; },
    // the buttons in view, and the largest thing to draw on
    tools() {
      lines(modal() || document.body);
      const at = e => { const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom].map(Math.round); };
      const all = []; for (const w of things) { const e = w?.deref(); if (e?.isConnected && shown(e)) { const r = role(e) || 'item'; all.push([r, name(e), state(e, r) + (/(^| )(on|active|selected)( |$)/.test(e.className?.toString() || '') ? ' on' : ''), ...at(e)]); } }
      const size = e => { const b = e.getBoundingClientRect(); return b.width * b.height; };
      const page = [...document.querySelectorAll('canvas,svg')].filter(shown).sort((a, b) => size(b) - size(a))[0];
      return { all, page: page && size(page) > 90000 ? at(page) : null };
    },
    // what is wrong with the look of a page a job made itself: words that something covers, that lie on each other, that are cut off or hardly to be read
    flaws() {
      const doc = document.scrollingElement || document.documentElement, was = [scrollX, scrollY], out = [], all = [];
      const say = s => { if (out.length < 8 && !out.includes(s)) out.push(s); };
      const rgb = c => { const m = /rgba?\(([\d.]+)[, ]+([\d.]+)[, ]+([\d.]+)(?:[,/ ]+([\d.]+))?/.exec(c || ''); return m && [+m[1], +m[2], +m[3], m[4] === undefined ? 1 : +m[4]]; };
      const light = c => { const f = v => (v /= 255) <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; return .2126 * f(c[0]) + .7152 * f(c[1]) + .0722 * f(c[2]); };
      const paints = e => { const s = styleOf(e); if (+s.opacity < .3 || s.visibility !== 'visible') return false; if (e.matches('img,canvas,video')) return true; if (e.ownerSVGElement) return !e.matches('text,tspan') && s.fill !== 'none' && (rgb(s.fill)?.[3] ?? 1) * +s.fillOpacity > .4; return (rgb(s.backgroundColor)?.[3] ?? 0) > .4 || s.backgroundImage !== 'none' && !/^(?:linear|radial|repeating)-gradient\(.*(?:transparent|, 0(?:\.\d+)?\))/.test(s.backgroundImage); };
      const label = e => e.localName + (typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\s+/)[0] : e.id ? '#' + e.id : '');
      const walk = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_TEXT), range = document.createRange();
      for (let t; all.length < 500 && (t = walk.nextNode());) {
        const e = t.parentElement; if (!t.data.trim() || !e || e.matches('script,style,title,desc,noscript,option')) continue;
        const s = styleOf(e); if (s.visibility !== 'visible' || +s.opacity === 0) continue;
        range.selectNodeContents(t);
        for (const r of range.getClientRects()) if (r.width > 3 && r.height > 3) all.push({ e, t: cut(tidy(t.data), 50), l: r.left + scrollX, r: r.right + scrollX, a: r.top + scrollY, b: r.bottom + scrollY });
      }
      const wide = Math.max(innerWidth, 1);
      for (const w of all) {
        const mid = (w.a + w.b) / 2, high = w.b - w.a;
        if (w.r > wide + 3 || w.l < -3) say(`“${w.t}” runs out of the page at the side`);
        for (let up = w.e; up && up !== document.body && up !== document.documentElement; up = up.parentElement) {
          const s = styleOf(up); if (!/hidden|clip/.test(s.overflowX + s.overflowY)) continue;
          const p = up.getBoundingClientRect(), l = p.left + scrollX, a = p.top + scrollY;
          if (w.r > l + p.width + 3 || w.l < l - 3 || w.b > a + p.height + high / 3 || w.a < a - high / 3) { say(`“${w.t}” is cut off by the edge of ${label(up)}`); break; }
        }
        scrollTo(0, Math.max(0, mid - innerHeight / 2));
        const y = mid - scrollY; let hit = null;
        for (const k of [.08, .3, .5, .7, .92]) {
          const x = w.l + (w.r - w.l) * k - scrollX; if (x < 0 || y < 0 || x > innerWidth || y > innerHeight) continue;
          for (const o of document.elementsFromPoint(x, y)) { if (o === w.e || w.e.contains(o) || o.contains(w.e)) break; if (paints(o)) { hit = o; break; } }
          if (hit) break;
        }
        if (hit) { say(`“${w.t}” is covered by ${label(hit)}`); continue; }
        // against the color right behind it. A picture or a gradient there is not judged
        let back = null; for (let up = w.e; up; up = up.parentElement) { const s = styleOf(up); if (s.backgroundImage !== 'none' || up.ownerSVGElement) { back = 0; break; } const c = rgb(s.backgroundColor); if (c && c[3] > .9) { back = c; break; } if (/absolute|fixed/.test(s.position)) { back = 0; break; } }
        const ink = rgb(styleOf(w.e).color);
        if (back !== 0 && ink && ink[3] > .9) { const a = light(ink), b = light(back || [255, 255, 255]), ratio = (Math.max(a, b) + .05) / (Math.min(a, b) + .05); if (ratio < 2.2) say(`“${w.t}” is hardly to be read: its color is too close to the one behind it`); }
      }
      for (let i = 0; i < all.length && out.length < 8; i++) for (let j = i + 1; j < all.length; j++) {
        const p = all[i], q = all[j]; if (p.e === q.e) continue;
        const x = Math.min(p.r, q.r) - Math.max(p.l, q.l), y = Math.min(p.b, q.b) - Math.max(p.a, q.a);
        if (x > 6 && y > Math.min(p.b - p.a, q.b - q.a) * .45 && x * y > .15 * Math.min((p.r - p.l) * (p.b - p.a), (q.r - q.l) * (q.b - q.a))) say(`“${p.t}” and “${q.t}” lie on top of each other`);
      }
      if (!out.length && doc.scrollWidth > wide + 8) say(`It is ${doc.scrollWidth} wide where only ${wide} show`);
      scrollTo(...was);
      return out;
    },
    node(n) { return find(n); },
  };
  function hidden(e, x, y) {
    let d = e.ownerDocument, lx = x, ly = y, w = d.defaultView;
    const frames = []; while (w && w !== globalThis && w.frameElement) { frames.unshift(w.frameElement); w = w.parent; }
    for (const f of frames) { // something may lie over the frame it is in
      const on = f.ownerDocument.elementFromPoint(lx, ly); if (on && on !== f) return on;
      const p = f.getBoundingClientRect(); lx -= p.left + f.clientLeft; ly -= p.top + f.clientTop;
    }
    let t = d.elementFromPoint(lx, ly); while (t?.shadowRoot?.elementFromPoint(lx, ly) && t.shadowRoot.elementFromPoint(lx, ly) !== t) t = t.shadowRoot.elementFromPoint(lx, ly);
    if (!t) return d.body || e; if (t === e || e.contains(t) || t.contains(e) && !t.matches('body,html') && t.getBoundingClientRect().width < e.getBoundingClientRect().width * 3) return null;
    const root = e.getRootNode(); if (root.host && (root.host === t || root.host.contains(t))) return null;
    if (e.labels && [...e.labels].some(l => l.contains(t)) || t.closest?.('label')?.control === e) return null;
    return t.contains(e) ? null : t;
  }
  observe(document.documentElement || document);
})();
