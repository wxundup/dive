import { useLayoutEffect } from 'react';
import { useIsPresent } from 'motion/react';
import ICONS from './icons.js';

export const Icon = ({ n, className = '' }) => <svg className={'i ' + className} viewBox="0 0 256 256" aria-hidden dangerouslySetInnerHTML={{ __html: ICONS[n] }} />;
export const STEP = { research: 'magnifying-glass-bold', search: 'magnifying-glass-bold', read: 'book-open-text-bold', wake: 'microphone-fill', mark: 'pencil-simple-line-bold', draw: 'pencil-simple-line-bold', board: 'pencil-simple-line-bold', unmark: 'eraser-bold', show: 'chart-bar-bold', reflex: 'lightning-bold', click: 'cursor-click-bold', type: 'keyboard-bold', key: 'keyboard-bold', scroll: 'arrows-down-up-bold', drag: 'cursor-click-bold', hover: 'cursor-click-bold', open: 'app-window-bold', focus: 'app-window-bold', move: 'app-window-bold', url: 'globe-simple-bold', say: 'chat-circle-text-bold', you: 'arrow-bend-down-right-bold' };

const NAMES = { ctrl: 'Ctrl', control: 'Ctrl', shift: 'Shift', alt: 'Alt', win: 'Win', windows: 'Win', enter: 'Enter', return: 'Enter', esc: 'Esc', escape: 'Esc', tab: 'Tab', backspace: 'Backspace', delete: 'Del', space: 'Space', pageup: 'Page up', pagedown: 'Page down', left: '←', right: '→', up: '↑', down: '↓', playpause: 'Play or pause', nexttrack: 'Next track', prevtrack: 'Last track', volumeup: 'Volume up', volumedown: 'Volume down', mute: 'Mute' };
const keys = (combo) => (combo.endsWith('++') ? [...combo.slice(0, -2).split('+'), '+'] : combo.split('+')).filter(Boolean).map((k) => NAMES[k.trim().toLowerCase()] || (k.trim().length === 1 ? k.trim().toUpperCase() : k.trim()));
// What Dive is doing this moment. Keys look like keys.
export function Act({ kind, text }) {
  const combo = kind === 'key' && text.replace(/^Press /, '');
  return <><Icon n={STEP[kind] || 'check-bold'} className="lead" />{combo ? <span className="keys">{keys(combo).map((k, i) => <kbd key={i}>{k}</kbd>)}</span> : <span className="what">{text}</span>}</>;
}
// Words appear one by one as they are recognised; words already shown stay still.
export const Words = ({ text, stagger = 0 }) => text.split(' ').map((w, i) => <span key={i + w.replace(/\W+$/, '')}><span className="w" style={{ animationDelay: Math.min(i, 24) * stagger + 'ms' }}>{w}</span>{' '}</span>);

export function useSize(ref, on) {
  const here = useIsPresent();  // a view on its way out no longer sets the size
  useLayoutEffect(() => {
    if (!here) return;
    const tell = () => ref.current && on([ref.current.offsetWidth, ref.current.offsetHeight]);
    tell(); const ro = new ResizeObserver(tell); ro.observe(ref.current); return () => ro.disconnect();
  }, [here]);
}
