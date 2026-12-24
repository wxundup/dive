// A clipboard of the job's own. What a page copies stays in here, and the clipboard of the user is never touched.
(() => {
  if (window.__clip) return;
  const mine = { text: '', html: '', at: 0, taken: null, printed: 0 };
  // windows of the system that nobody would see or answer here. Without them a page downloads and uploads the plain way
  for (const k of ['showSaveFilePicker', 'showOpenFilePicker', 'showDirectoryPicker']) try { delete window[k]; } catch { }
  window.print = () => { mine.printed = Date.now(); };
  Object.defineProperty(window, '__clip', { value: mine });
  const put = (text, html) => { mine.text = String(text ?? ''); mine.html = String(html ?? ''); mine.at = Date.now(); };
  // where the cursor is, also in a frame of the same site. null: in a frame of another one
  const inside = () => {
    let d = document;
    for (;;) {
      const e = d.activeElement;
      if (!e || !/^I?FRAME$/.test(e.tagName)) return d;
      let next = null;
      try { next = e.contentDocument; } catch { }
      if (!next) return null;
      d = next;
    }
  };
  const chosen = d => {
    const e = d.activeElement;
    if (e && /^(INPUT|TEXTAREA)$/.test(e.tagName)) { try { return [e.value.slice(e.selectionStart, e.selectionEnd), '']; } catch { return ['', '']; } }
    const s = d.getSelection();
    if (!s || !s.rangeCount || s.isCollapsed) return ['', ''];
    const box = d.createElement('div');
    box.append(s.getRangeAt(0).cloneContents());
    return [s.toString(), box.innerHTML];
  };
  const command = Document.prototype.execCommand;
  const send = (d, kind, data) => {
    const W = d.defaultView;
    return !(d.activeElement || d.body || d).dispatchEvent(new W.ClipboardEvent(kind, { clipboardData: data, bubbles: true, cancelable: true, composed: true }));
  };
  mine.take = kind => {
    const d = inside();
    if (!d) return 'elsewhere';
    const data = new DataTransfer();
    if (send(d, kind, data)) { put(data.getData('text/plain'), data.getData('text/html')); return true; }
    const [text, html] = chosen(d);
    if (!text && !html) return false;
    put(text, html);
    if (kind === 'cut') command.call(d, 'delete');
    return true;
  };
  // true: the page took it itself. false: it has to be written into the field
  mine.give = () => {
    const d = inside();
    if (!d) return 'elsewhere';
    const data = new DataTransfer();
    data.setData('text/plain', mine.text);
    if (mine.html) data.setData('text/html', mine.html);
    return send(d, 'paste', data);
  };
  // The browser itself must do nothing on that key, because it would use the clipboard of Windows. Whether the page does something is noted instead
  mine.listen = () => {
    const d = inside();
    if (!d) return 'elsewhere';
    mine.taken = false;
    d.defaultView.addEventListener('keydown', e => {
      e.preventDefault();
      Object.defineProperty(e, 'defaultPrevented', { get: () => mine.taken });
      Object.defineProperty(e, 'preventDefault', { value: () => { mine.taken = true; } });
    }, { once: true, capture: true });
    return true;
  };
  Document.prototype.execCommand = function (name, ...more) {
    return /^(copy|cut)$/i.test(name) ? mine.take(String(name).toLowerCase()) === true : command.call(this, name, ...more);
  };
  const C = window.Clipboard && Clipboard.prototype;
  if (C) {
    const read = async item => { const b = await item; return typeof b === 'string' ? b : b.text(); };
    C.writeText = async text => put(text);
    C.write = async items => {
      const it = items[0], has = k => it.types.includes(k);
      put(has('text/plain') ? await read(it.getType('text/plain')) : '', has('text/html') ? await read(it.getType('text/html')) : '');
    };
    C.readText = async () => mine.text;
    C.read = async () => [new ClipboardItem({ 'text/plain': new Blob([mine.text], { type: 'text/plain' }), ...(mine.html ? { 'text/html': new Blob([mine.html], { type: 'text/html' }) } : {}) })];
  }
})();
