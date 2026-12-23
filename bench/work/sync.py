"""Inline the kit into every app and build tasks.json from tasks/*.py."""
import json, re, runpy, pathlib
root = pathlib.Path(__file__).parent
kit = {n: (root / 'kit' / f'kit.{n}').read_text(encoding='utf-8') for n in ('css', 'js')}
kit['chat'] = (root / 'kit' / 'chat.js').read_text(encoding='utf-8')
for f in sorted((root / 'apps').glob('*.html')):
    s = f.read_text(encoding='utf-8')
    for n, body in kit.items():
        s = re.sub(rf'/\*<kit-{n}>\*/.*?/\*</kit-{n}>\*/', lambda _: f'/*<kit-{n}>*/\n{body}/*</kit-{n}>*/', s, flags=re.S)
    f.write_text(s, encoding='utf-8', newline='\n')

def T(id, kind, level, say, expect, solve=None, never=(), then=(), start=None, apps=None, **extra):
    """expect/never items: (name, js[, app]) | (name, {'says': [...]}) | (name, {'marks': js, 'app': ...})."""
    apps = apps.split() if apps else list(solve)
    first = apps[0]
    def item(e):
        if isinstance(e[1], dict):
            d = {'name': e[0], **e[1]}
            if 'marks' in d:
                d['marks'] = {'app': d.pop('app', first), 'js': d['marks']}
            return d
        return {'name': e[0], 'js': e[1], 'app': e[2] if len(e) > 2 else first}
    if isinstance(solve, str):
        solve = {first: solve}
    tasks.append({'id': id, 'kind': kind, 'level': level, 'apps': apps, 'start': start or {}, 'say': say, 'then': list(then),
            'expect': [item(e) for e in expect], 'never': [item(e) for e in never], 'solve': solve or {}, **extra})

tasks = []
for f in sorted((root / 'tasks').glob('*.py')):
    runpy.run_path(str(f), init_globals={'T': T})
ids = [t['id'] for t in tasks]
assert len(ids) == len(set(ids)), 'task ids repeat'
(root / 'tasks.json').write_text('[\n' + ',\n'.join(json.dumps(t, ensure_ascii=False) for t in tasks) + '\n]\n', encoding='utf-8', newline='\n')
