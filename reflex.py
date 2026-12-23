"""Reflexes: what has to happen faster than any model can answer, such as steering a game or clicking the moment something appears.

The model writes one small function. Dive runs it here for every new picture of the screen, dozens of times a second, without the model.
The function can look at colors, press single keys and click, inside the window it was written for. It cannot do anything else: no files,
no network, no imports. That is why it needs no permission first, unlike a script (see commands.py).
"""
import ast, collections, math, re, time

import numpy as np
from PIL import Image, ImageDraw

LONGEST, FROZEN = 300, 2.5  # seconds: the most a reflex may run, and without any change after a key was pressed until it counts as over
KEYS = {*"abcdefghijklmnopqrstuvwxyz0123456789", "up", "down", "left", "right", "space", "shift"}
METHODS = {"append", "pop", "get", "items", "keys", "values", "add", "remove", "discard", "clear", "index", "count", "insert", "sort", "reverse", "update", "setdefault", "copy", "popleft", "union", "difference"}
BUILTINS = {f.__name__: f for f in (abs, min, max, sum, len, round, sorted, reversed, enumerate, zip, int, float, str, bool, list, dict, set, tuple, any, all, isinstance)}
BUILTINS["range"] = lambda *a: range(*a) if len(range(*a)) <= 200_000 else range(200_000)
NODES = tuple(getattr(ast, n) for n in """Module FunctionDef arguments arg Return Assign AugAssign AnnAssign For While If With Expr Pass Break Continue BoolOp BinOp UnaryOp IfExp Dict Set ListComp SetComp
    DictComp GeneratorExp Compare Call Constant Attribute Subscript Starred Name List Tuple Slice Load Store Del Delete And Or Add Sub Mult Div Mod FloorDiv Not UAdd USub Eq NotEq Lt LtE Gt GtE Is IsNot In NotIn
    comprehension keyword Lambda NamedExpr JoinedStr FormattedValue Global Nonlocal BitOr BitAnd BitXor Try ExceptHandler""".split() if n != "With")

MANUAL = r"""Write the reflex now. It is one Python function that Dive runs on this PC for every new picture of the screen, about 40 times a second, without asking you. Reply with one line:
{"a":"reflex","goal":"reach 5 points","box":[x0,y0,x1,y1],"me":[x0,y0,x1,y1],"secs":90,"code":"def step(s):\n    ..."}
box: the part of the screenshot to watch, tight around what moves. me: the edges of the player's figure as you see them now, if there is one; the code can use it as me[0] to me[3]. It does not follow the player: find what moves again in every picture. All places in the code are in the pixels of this screenshot, like in your other actions.
step(s) is called for every picture. s is a dict that is kept between calls and starts empty. Return None to go on, or a short text to finish, such as "Reached 5".

There is no import, no class and no attribute except the usual methods of lists, dicts and sets. These functions are there:
moving("red",x0,y0,x1,y1,least=30)   blobs of that color as (x,y,width,height,vx,vy): x,y is the middle, vx,vy the speed in pixels a second. The biggest first
find("red",x0,y0,x1,y1,least=30)   the same without the speed. Without an area: the whole box
share(x0,y0,x1,y1,"red")   how much of that area has that color, from 0 to 1.   color(x,y)   the name of the color at a place
The names are black, gray, white, red, orange, brown, yellow, green, cyan, blue, purple and pink. Dark gray such as #535353 is gray
press("left")   tap a key. hold("left") and release("left") keep it down. Keys: arrows, letters, digits, space, shift
click(x,y)   move(x,y)
coming("gray",x0,y0,x1,y1,at)   the seconds until the nearest thing of that color that moves left through the area has its middle at x = at, or None. From the left to the right use coming(...,"right"), down "down", up "up", then at is a y for those
lanes("orange",x0,y0,x1,y1,n)   the area cut into n columns: for each, how many pixels are free from its bottom up to the first thing of that color
gap("green",x0,y0,x1,y1)   the first opening from the left edge of the area on, between obstacles of that color above and below: (middle y, height, x where it starts), or None
snake(x0,y0,x1,y1,cols,rows,"blue","red")   plays snake by itself on the board with those edges: finds the snake and the food by color, starts, steers and avoids the walls and itself. Call it for every picture. Returns how much it has eaten
cells(x0,y0,x1,y1,cols,rows)   another board as rows of cells, g[row][col]. Each cell is a dict of color name to share, such as {"green":0.7,"blue":0.3}
path((col,row),(col,row),blocked,cols,rows)   the shortest way on a board as a list of cells after the start, or []. blocked is a set of (col,row)
secs()   seconds since the start. log("text")   for yourself, you get it back at the end

Your reflex ends when step returns a text, when the time is up, when the picture stops changing after a key press (often: game over), or when the user stops it. You then get what it logged, and the last moments as pictures if it did not finish.
Keep it short: ten lines are usually enough. Find things by color instead of trusting places you read off the picture, but look only in the area where they can be, so that the score, the ground and the player itself are not taken for something else.
Things are blobs of touching pixels of one color: an obstacle that stands on a line of the same color is one blob with it, so end the area just above that line.
Press a key once when it has to change, not for every picture: remember in s when you last pressed.
Start the game inside step if it waits for a key. If there is a button to press first, click it with a normal action before the reflex, in the same reply.

Snake. Columns are the width of the board divided by the size of one square:
def step(s):
    if snake(79,479,674,1004,17,15,'blue','red') >= 5: return 'Reached 5'

Jumping over what comes from the right (gray here). A jump often lasts 0.5 to 0.7 s and its top belongs over the obstacle, so press when the obstacle is about 0.3 s away:
def step(s):
    if 'n' not in s: s['n'] = 0; s['t'] = 0.5; press('space'); return None
    left = coming('gray', me[2]+3, me[1]+5, 900, me[3]-3, (me[0]+me[2])/2)
    if left is not None and left < 0.3 and secs() > s['t']:
        press('space'); s['t'] = secs() + 0.4; s['n'] += 1
    if s['n'] >= 8 and secs() > s['t'] + 0.5: return 'Jumped 8'

Flying through gaps between green obstacles, where each press goes up and it falls by itself. The player only moves up and down, so look for it in its own column:
def step(s):
    b = find('yellow', me[0], 100, me[2], 700)
    if not b: return None
    g = gap('green', me[0]-4, 100, 900, 700)
    low = g[0] + g[1]*0.12 if g else 400
    if b[0][1] > low and secs() > s.get('t',0): press('space'); s['t'] = secs() + 0.12

Getting out of the way in lanes (here 5 lanes, orange things fall, each press moves one lane). End the area at the player's lower edge:
def step(s):
    d = lanes('orange', 100, 100, 500, me[3], 5)
    p = find('red', 100, me[1], 500, me[3])
    if not p or secs() < s.get('t',0): return None
    i = int((p[0][0]-100) // 80)
    if d[i] < 250:
        best = max([j for j in (i-1,i,i+1) if 0 <= j < 5], key=lambda j: d[j])
        if best != i: press('right' if best > i else 'left'); s['t'] = secs() + 0.1

Keeping something under what falls: hold the key towards it, let go when it is within a few pixels. Aim at where it will land: x + vx * time left, turned back at the walls."""


class Refused(ValueError):
    """The code is not a reflex Dive runs. The model gets the reason and writes it again."""


def _sized(x):
    if isinstance(x, int) and abs(x) > 10 ** 40 or hasattr(x, "__len__") and len(x) > 50_000:
        raise Refused("a reflex cannot make anything that big")
    return x


def _times(a, b):
    long, n = (a, b) if hasattr(a, "__len__") else (b, a)
    if hasattr(long, "__len__") and isinstance(n, int) and len(long) * n > 50_000:
        raise Refused("a reflex cannot make anything that big")
    return _sized(a * b)


def _rest(a, b):
    if isinstance(a, str):
        raise TypeError("% only works with numbers")
    return a % b


class Guard(ast.NodeTransformer):
    """Every round of a loop and every call is counted, and nothing can grow without end. So no reflex can hang or fill the memory."""
    SAFE = {ast.Add: "_plus", ast.Mult: "_times", ast.Mod: "_rest"}

    @staticmethod
    def call(name, *args):
        return ast.Call(ast.Name(name, ast.Load()), list(args), [])

    def counted(self, n):
        self.generic_visit(n)
        n.body.insert(0, ast.Expr(self.call("_round")))
        return n

    visit_For = visit_While = visit_FunctionDef = counted

    def visit_Lambda(self, n):
        self.generic_visit(n)
        n.body = ast.BoolOp(ast.Or(), [self.call("_round"), n.body])
        return n

    def visit_comprehension(self, n):
        self.generic_visit(n)
        n.iter = self.call("_each", n.iter)
        return n

    def visit_BinOp(self, n):
        self.generic_visit(n)
        return ast.copy_location(self.call(self.SAFE[type(n.op)], n.left, n.right), n) if type(n.op) in self.SAFE else n

    def visit_AugAssign(self, n):
        value = {**{f: getattr(n.target, f) for f in n.target._fields if f != "ctx"}, "ctx": ast.Load()}
        same = ast.copy_location(type(n.target)(**value), n.target)
        return ast.copy_location(ast.Assign([self.visit(n.target)], self.visit(ast.copy_location(ast.BinOp(same, n.op, n.value), n))), n)


def allow(code):
    """Checks every part of the code against a short list of what is allowed, and returns it ready to run."""
    code = code.strip()
    code = re.sub(r"^```\w*\n|\n```$", "", code)
    try:
        tree = ast.parse(code)
    except SyntaxError as e:
        raise Refused(f"the reflex is not valid Python: {e.msg}, line {e.lineno}") from None
    for n in ast.walk(tree):
        if not isinstance(n, NODES):
            raise Refused(f"a reflex cannot use {type(n).__name__}")
        if isinstance(n, ast.Attribute) and n.attr not in METHODS:
            raise Refused(f"a reflex cannot use .{n.attr}")
        name = getattr(n, "id", None) or getattr(n, "arg", None) or getattr(n, "name", None)
        if isinstance(name, str) and "__" in name:
            raise Refused("a reflex cannot use names with __")
        if isinstance(n, ast.FunctionDef) and n.decorator_list:
            raise Refused("a reflex cannot use decorators")
        if isinstance(n, ast.FormattedValue) and n.format_spec and re.search(r"\d{3}", ast.unparse(n.format_spec)):
            raise Refused("a reflex cannot write numbers that wide")
    if not any(isinstance(n, ast.FunctionDef) and n.name == "step" for n in tree.body):
        raise Refused("a reflex needs a function step(s)")
    return compile(ast.fix_missing_locations(Guard().visit(tree)), "reflex", "exec")


NAMES = ("black", "gray", "white", "red", "orange", "brown", "yellow", "green", "cyan", "blue", "purple", "pink")


def names(px):
    """The color name of every pixel, as an index into NAMES. px: an array of red, green, blue."""
    p = px.astype(np.int16)
    r, g, b = p[..., 0], p[..., 1], p[..., 2]
    hi, lo = p.max(-1), p.min(-1)
    d = hi - lo
    safe = np.where(d == 0, 1, d).astype(np.float32)
    hue = np.where(hi == r, (g - b) / safe % 6, np.where(hi == g, (b - r) / safe + 2, (r - g) / safe + 4)) * 60
    out = np.select([hue < 16, hue < 42, hue < 65, hue < 165, hue < 197, hue < 255, hue < 290, hue < 345], [3, 4, 6, 7, 8, 9, 10, 11], 3)
    out = np.where((out == 4) & (hi < 150), 5, out)
    out = np.where((out == 3) & (hi > 200) & (lo > 140), 11, out)
    plain = d * 100 < hi * 16
    return np.where(hi < 45, 0, np.where(plain, np.where(hi > 205, 2, 1), out))


class Over(Exception):
    """The game has ended."""


def of(found, color):
    """Where that color is. Orange and brown are the same color in light and shadow, so either name finds both."""
    if color not in NAMES:
        raise ValueError(f"there is no color {color!r}. The names are {', '.join(NAMES)}")
    return (found == 4) | (found == 5) if color in ("orange", "brown") else found == NAMES.index(color)


def things(px, most=26):
    """The colored things in a picture with their edges, measured, so that nobody has to guess a color or a place."""
    look, out = Reflex(None, None, lambda x, y: (float(x), float(y))), []
    look.now, look.box, look.zero, look.scale = px, (0, 0, px.shape[1], px.shape[0]), (0, 0), 1
    for name in NAMES:
        if name != "brown":
            out += [(w * h, name, x, y, w, h) for x, y, w, h in look.find(name, least=400 if name in ("black", "gray", "white") else 90) if min(w, h) > 5 and w * h < .8 * px.shape[0] * px.shape[1]]
    out = sorted(sorted(out, reverse=True)[:most], key=lambda t: t[1])
    return ", ".join(f"{name} [{x - w / 2:.0f},{y - h / 2:.0f},{x + w / 2:.0f},{y + h / 2:.0f}]" for _, name, x, y, w, h in out)


def path(start, goal, blocked, cols, rows):
    start, goal, blocked = tuple(start), tuple(goal), set(blocked)
    came, todo = {start: None}, collections.deque([start])
    while todo:
        at = todo.popleft()
        if at == goal:
            way = []
            while came[at] is not None:
                way.append(at)
                at = came[at]
            return way[::-1]
        for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            n = (at[0] + dx, at[1] + dy)
            if 0 <= n[0] < cols and 0 <= n[1] < rows and n not in came and (n not in blocked or n == goal):
                came[n] = at
                todo.append(n)
    return []


def room(start, blocked, cols, rows):
    seen, todo = {tuple(start)}, [tuple(start)]
    while todo:
        x, y = todo.pop()
        for n in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
            if 0 <= n[0] < cols and 0 <= n[1] < rows and n not in seen and n not in blocked:
                seen.add(n)
                todo.append(n)
    return len(seen)


class Reflex:
    """grab(box) gives the pixels of a part of the screen, box and places in screen pixels. body: key(name, down), click(x, y), move(x, y),
    check() that raises when the user stops it, and front() that is false once another window is in front. avoid: areas it must not click."""
    TAP = 0.03  # seconds a tapped key stays down, so that games that look once per picture notice it

    def __init__(self, grab, body, to_screen, avoid=()):
        self.grab, self.body, self.to_screen, self.avoid = grab, body, to_screen, avoid
        self.down, self.ups, self.logged, self.pressed, self.rounds, self.looks = set(), [], [], collections.Counter(), 0, 0
        self.boards, self.sought, self.found = {}, set(), set()
        self.seen, self.snakes, self.film, self.taps, self.at, self.film_from = {}, {}, collections.deque(maxlen=50), [], 0.0, 0.0

    # --- what the code can use -------------------------------------------------
    def _area(self, x0, y0, x1, y1):
        (l, t), (r, b) = self.to_screen(x0, y0), self.to_screen(x1, y1)
        h, w = self.now.shape[:2]
        l, t, r, b = (int(round(v)) for v in (l - self.box[0], t - self.box[1], r - self.box[0], b - self.box[1]))
        return max(0, min(l, w - 1)), max(0, min(t, h - 1)), max(1, min(r, w)), max(1, min(b, h))

    def cells(self, x0, y0, x1, y1, cols, rows):
        cols, rows = max(1, min(int(cols), 80)), max(1, min(int(rows), 80))
        (l, t), (r, b), n = self.to_screen(x0, y0), self.to_screen(x1, y1), 7
        xs = l - self.box[0] + (np.arange(cols * n) + .5) * (r - l) / (cols * n)
        ys = t - self.box[1] + (np.arange(rows * n) + .5) * (b - t) / (rows * n)
        h, w = self.now.shape[:2]
        got = names(self.now[np.clip(ys, 0, h - 1).astype(int)][:, np.clip(xs, 0, w - 1).astype(int)]).reshape(rows, n, cols, n)
        shares = np.stack([(got == i).mean((1, 3)) for i in range(len(NAMES))], -1)
        return [[{NAMES[i]: round(float(v), 2) for i, v in enumerate(c) if v >= .04} for c in row] for row in shares]

    def share(self, x0, y0, x1, y1, color):
        l, t, r, b = self._area(x0, y0, x1, y1)
        return float((of(names(self.now[t:max(b, t + 1), l:max(r, l + 1)][::2, ::2]), color)).mean())

    def color(self, x, y):
        l, t, _, _ = self._area(x, y, x + 1, y + 1)
        return NAMES[int(names(self.now[t, l]))]

    def find(self, color, x0=None, y0=None, x1=None, y1=None, least=30):
        l, t, r, b = self._area(x0, y0, x1, y1) if x0 is not None else (0, 0, self.now.shape[1], self.now.shape[0])
        k = 2 if (r - l) * (b - t) < 700_000 else 3
        spots = of(names(self.now[t:b:k, l:r:k]), color)
        self.sought.add(color)
        out, (ys, xs) = [], np.nonzero(spots)
        if not len(xs) or len(xs) > 120_000:
            return []
        self.found.add(color)
        todo = set(zip(xs.tolist(), ys.tolist()))
        while todo:
            stack, seen = [todo.pop()], []
            while stack:
                x, y = stack.pop()
                seen.append((x, y))
                for n in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
                    if n in todo:
                        todo.remove(n)
                        stack.append(n)
            if len(seen) * k * k >= least * self.scale ** 2:
                ax, ay = [p[0] for p in seen], [p[1] for p in seen]
                cx, cy = self.box[0] + l + (min(ax) + max(ax) + 1) / 2 * k, self.box[1] + t + (min(ay) + max(ay) + 1) / 2 * k
                out.append((len(seen), (round((cx - self.zero[0]) / self.scale, 1), round((cy - self.zero[1]) / self.scale, 1), round((max(ax) - min(ax) + 1) * k / self.scale, 1), round((max(ay) - min(ay) + 1) * k / self.scale, 1))))
        return [b for _, b in sorted(out, reverse=True)[:40]]

    def moving(self, color, x0=None, y0=None, x1=None, y1=None, least=30):
        """find(), with the speed of each blob: how far it came from the nearest one of about the same size a moment ago."""
        now, key = self.at, (color, x0, y0, x1, y1, least)
        past = self.seen.setdefault(key, collections.deque(maxlen=60))
        blobs, out = self.find(color, x0, y0, x1, y1, least), []
        while len(past) > 1 and now - past[1][0] >= .06:
            past.popleft()
        for b in blobs:
            v = (0.0, 0.0)
            if past and (gone := now - past[0][0]) > .012:
                near = [o for o in past[0][1] if abs(o[2] - b[2]) <= 6 + .35 * max(o[2], b[2]) and abs(o[3] - b[3]) <= 6 + .35 * max(o[3], b[3])]
                o = min(near, key=lambda o: (o[0] - b[0]) ** 2 + (o[1] - b[1]) ** 2, default=None)
                if o and math.hypot(o[0] - b[0], o[1] - b[1]) < 20 + 2500 * gone:
                    # the edges: something that is still coming into the area grows, and its middle moves at half the speed
                    v = tuple(max(((b[i] - b[i + 2] / 2) - (o[i] - o[i + 2] / 2), (b[i] + b[i + 2] / 2) - (o[i] + o[i + 2] / 2)), key=abs) / gone for i in (0, 1))
            out.append((*b, round(v[0]), round(v[1])))
        past.append((now, blobs))
        return out

    def coming(self, color, x0, y0, x1, y1, at, way="left"):
        """Seconds until the nearest blob that moves that way has its middle at that place."""
        i, sign = {"left": (0, -1), "right": (0, 1), "up": (1, -1), "down": (1, 1)}.get(way, (0, -1))
        left = [(at - b[i]) / b[i + 4] for b in self.moving(color, x0, y0, x1, y1) if b[i + 4] * sign > 15 and (at - b[i]) * sign > 0]
        return round(min(left), 3) if left else None

    def lanes(self, color, x0, y0, x1, y1, n):
        """For each of n columns, how much room there is above the bottom edge."""
        out, n = [], max(1, min(int(n), 40))
        for i in range(n):
            w = (x1 - x0) / n
            l, t, r, b = self._area(x0 + w * (i + .15), y0, x0 + w * (i + .85), y1)
            rows = np.nonzero(of(names(self.now[t:b:2, l:r:2]), color).mean(1) > .12)[0]
            out.append(round((b - t - (rows[-1] * 2 + 2 if len(rows) else 0)) / self.scale))
        return out

    def gap(self, color, x0, y0, x1, y1):
        """Goes from left to right to the first obstacle, and gives its opening: the longest part of that column without the color."""
        if self.me and x0 < self.me[2] + 25 and self.me[0] < x1:  # what the player has passed does not matter, what it is still in does
            x0 = self.me[0] - 4
        l, t, r, b = self._area(x0, y0, x1, y1)
        solid = of(names(self.now[t:b:2, l:r:2]), color)
        full = solid.mean(0) > .2
        if not full.any():
            return None
        c = int(full.argmax())
        column = np.concatenate(([True], solid[:, min(c + 2, solid.shape[1] - 1)], [True]))
        edges = np.nonzero(column)[0]
        k = int(np.diff(edges).argmax())
        top, bottom = edges[k] * 2, (edges[k + 1] - 1) * 2
        return (round((self.box[1] + t + (top + bottom) / 2 - self.zero[1]) / self.scale, 1), round((bottom - top) / self.scale, 1), round((self.box[0] + l + c * 2 - self.zero[0]) / self.scale, 1))

    def _board(self, x0, y0, x1, y1, cols, rows, me, food):
        """Checks the count of the squares: the food and the snake lie in the middle of theirs."""
        body, meal = self.find(me, x0, y0, x1, y1), self.find(food, x0, y0, x1, y1)
        if not body:
            there = {n: round(self.share(x0, y0, x1, y1, n), 3) for n in NAMES}
            raise ValueError(f"there is no {me} snake on that board. It has {', '.join(f'{n} {v:.1%}' for n, v in there.items() if v > .002)}")
        off = lambda at, start, size: abs(((at - start) / size) % 1 - .5) * 2
        def wrong(c, r):
            w, h = (x1 - x0) / c, (y1 - y0) / r
            miss = [off(f[0], x0, w) + off(f[1], y0, h) for f in meal[:1]] + [off(b[1], y0, h) if b[2] >= b[3] else off(b[0], x0, w) for b in body[:1] if min(b[2:4]) < 1.3 * max(w, h)]
            return sum(miss) + 6 * abs(w / h - 1) + .06 * (abs(c - cols) + abs(r - rows))
        return min(((c, r) for c in range(max(4, cols - 3), cols + 4) for r in range(max(4, rows - 3), rows + 4)), key=lambda n: wrong(*n))

    def snake(self, x0, y0, x1, y1, cols, rows, me="blue", food="red"):
        """Plays snake: follows its head from square to square and steers once in each. Returns how often the food has moved."""
        if (me, food) not in self.boards:
            self.boards[me, food] = self._board(x0, y0, x1, y1, int(cols), int(rows), me, food)
        cols, rows = self.boards[me, food]
        g = self.cells(x0, y0, x1, y1, cols, rows)
        if me == "brown" or food == "brown":
            g = [[{**c, "brown": c.get("brown", 0) + c.get("orange", 0)} for c in row] for row in g]
        k = self.snakes.setdefault((me, food), {"on": set(), "trail": [], "dir": None, "food": None, "ate": 0, "since": self.at, "tries": 0, "plan": None, "late": False, "full": .4, "turns": [], "ready": False, "moved": False, "over": False, "beats": [], "pace": 0, "still": self.at})
        if k["over"]:
            raise Over("the board is covered or the snake is gone, so the game is over")
        was = k["on"]
        on = k["on"] = {(c, r) for r in range(rows) for c in range(cols) if g[r][c].get(me, 0) > (.07 if (c, r) in was else .15)}
        meals = max(((g[r][c].get(food, 0), (c, r)) for r in range(rows) for c in range(cols) if (c, r) not in on), default=(0, None))
        if meals[0] > .15 and meals[1] != k["food"]:
            k["ate"] += k["food"] is not None
            k["food"] = meals[1]
        if not on:
            return k["ate"]
        trail, d, new = k["trail"], k["dir"], on - was
        if on != was:
            k["still"] = self.at
        step = lambda a, way: (a[0] + way[0], a[1] + way[1])
        inside = lambda c: 0 <= c[0] < cols and 0 <= c[1] < rows
        came, due = None, 0
        if len(k["beats"]) > 3:
            # The game moves it at a fixed beat. The beat is surer than how full a square looks, because the head swells near food.
            beats = k["beats"]
            apart = sorted((b - a) / (j - i) for i, a in enumerate(beats) for j, b in enumerate(beats) if j - i >= min(4, len(beats) // 2))
            k["pace"] = apart[len(apart) // 2]
            phase = sorted(t - i * k["pace"] for i, t in enumerate(beats))
            due = phase[len(phase) // 2] + len(beats) * k["pace"]
        if trail and d:
            # Only the square it was steered to, or the one straight ahead, can be the next. Its head swells when it opens its mouth, and that is no step.
            for way in dict.fromkeys((k["plan"] or d, d)):
                cell = step(trail[-1], way)
                if cell in on and (g[cell[1]][cell[0]].get(me, 0) > k["full"] and self.at > due - .12 * k["pace"] or due and self.at > due + .15 * k["pace"]) and cell not in trail[-3:] and (cell not in trail or cell in new):
                    came = way
                    break
            if came:
                if k["plan"] and (k["plan"] != d or came != d):  # a turn: did it come where it was meant to?
                    k["turns"] = (k["turns"] + [came != k["plan"]])[-6:]
                    if k["full"] > .3 and sum(k["turns"][-4:]) > 1:  # the keys come too late, so notice a new square sooner
                        k["full"], k["turns"], k["beats"] = .27, [], []
                    elif sum(k["turns"]) > 2:  # still: this game only turns one square later
                        k["late"] = True
                k["beats"] = (k["beats"] + [self.at])[-14:]
                k["dir"], k["since"], k["ready"], k["plan"] = came, self.at, True, k.pop("next", None) if k["late"] else None
                k["moved"] = True
                trail.append(step(trail[-1], came))
            elif k["moved"] and (len(on) > len(trail) + 9 or self.at - k["since"] > .8 and self.at - k["still"] > 1.2):
                k["over"] = True  # something else covers the board
            elif self.at - k["since"] > .3 and k["moved"] and new:  # lost: look for it again
                k["trail"], k["dir"] = trail, d = [], None
                k["beats"] = []
        if not trail:
            if was and new and len(new) < 4:
                near = [(n, (n[0] - o[0], n[1] - o[1])) for n in new for o in was if abs(n[0] - o[0]) + abs(n[1] - o[1]) == 1]
                if near:  # it moves already
                    head, d = near[0]
                    k["trail"], k["dir"], k["since"], k["ready"] = self._ordered(on, head), d, self.at, True
            elif self.at - k["since"] > .4 and k["tries"] < 6:  # it waits for a key
                k["tries"], k["since"], tip = k["tries"] + 1, self.at, max(on)
                if tip[0] + 1 >= cols or k["tries"] % 3 == 0:
                    self.press("space")
                else:
                    self.press("right")
                    k["trail"], k["dir"], k["plan"] = self._ordered(on, tip), (1, 0), (1, 0)
        elif not k["ready"] and self.at - k["since"] > 1:  # the first key did nothing
            k["trail"], k["dir"], k["plan"], k["since"] = [], None, None, self.at
        trail, d = k["trail"], k["dir"]
        if not (trail and d and k["ready"]):
            return k["ate"]
        k["ready"] = False
        while len(trail) > 1 and trail[0] not in on:
            trail.pop(0)
        body = trail
        if k["late"]:  # decide one square ahead
            d = k["plan"] or d
            body = trail + [step(trail[-1], d)]
        go = self._steer(body, d, k["food"], inside)
        if go:
            k["next" if k["late"] else "plan"] = go
            if go != d:
                self.press({(1, 0): "right", (-1, 0): "left", (0, 1): "down", (0, -1): "up"}[go])
        return k["ate"]

    @staticmethod
    def _ordered(on, head):
        """The squares of a snake from its tail to its head."""
        out, at = [head], head
        while near := [c for c in on if abs(c[0] - at[0]) + abs(c[1] - at[1]) == 1 and c not in out]:
            at = near[0]
            out.append(at)
        return out[::-1]

    @staticmethod
    def _way(body, goal, inside):
        """The shortest way from the head to a square. The body moves on meanwhile: a square is free again once its part has left."""
        leaves, came, todo = {c: i + 1 for i, c in enumerate(body)}, {body[-1]: None}, collections.deque([(body[-1], 0)])
        while todo:
            at, n = todo.popleft()
            if at == goal and n:
                way = []
                while came[at] is not None:
                    way.append(at)
                    at = came[at]
                return way[::-1]
            for c in ((at[0] + 1, at[1]), (at[0] - 1, at[1]), (at[0], at[1] + 1), (at[0], at[1] - 1)):
                if inside(c) and c not in came and leaves.get(c, 0) < n + 1:
                    came[c] = at
                    todo.append((c, n + 1))
        return []

    def _steer(self, body, d, food, inside):
        """To the food, if the tail can still be reached from there. Otherwise after the tail by the longest way round, until there is room."""
        head = body[-1]
        way = self._way(body, food, inside) if food else []
        if way:
            then = (body + way)[-len(body) - 1:]
            if len(body) < 6 or self._way(then, then[0], inside):
                return way[0][0] - head[0], way[0][1] - head[1]
        best = None
        for x, y in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            c = (head[0] + x, head[1] + y)
            if not inside(c) or c in body[1:]:
                continue
            then = body[1:] + [c]
            tail = self._way(then, then[0], inside)
            free = room(c, set(then), 80, 80) if not tail else 0
            score = (bool(tail), len(tail) or free, (x, y) == d)
            if best is None or score > best[0]:
                best = (score, (x, y))
        return best and best[1]

    def _name(self, key):
        key = {"arrowup": "up", "arrowdown": "down", "arrowleft": "left", "arrowright": "right", " ": "space"}.get(str(key).lower(), str(key).lower())
        if key not in KEYS:
            raise Refused(f"a reflex cannot press {key!r}")
        return key

    def press(self, key):
        key = self._name(key)
        self.release(key)
        self.hold(key)
        self.ups.append((time.perf_counter() + self.TAP, key))

    def hold(self, key):
        key = self._name(key)
        self.ups = [u for u in self.ups if u[1] != key]
        if key not in self.down:
            self.down.add(key)
            self.pressed[key] += 1
            self.taps.append((time.perf_counter(), key))
            self.body.key(key, True)

    def release(self, key):
        key = self._name(key)
        self.ups = [u for u in self.ups if u[1] != key]
        if key in self.down:
            self.down.discard(key)
            self.body.key(key, False)

    def _spot(self, x, y):
        X, Y = self.to_screen(x, y)
        l, t, r, b = self.whole
        if not (l <= X < r and t <= Y < b):
            raise Refused("a reflex can only use the mouse inside its window")
        return X, Y

    def click(self, x, y):
        X, Y = self._spot(x, y)
        if any(l <= X <= r and t <= Y <= b for l, t, r, b in self.avoid):
            raise Refused("that button sends, buys or deletes something, so a reflex cannot click it")
        self.pressed["click"] += 1
        self.body.click(X, Y)

    def move(self, x, y):
        self.body.move(*self._spot(x, y))

    def log(self, *what):
        if len(self.logged) < 25:
            self.logged.append(" ".join(str(w) for w in what)[:200])

    def _round(self):
        self.rounds += 1
        if self.rounds > 200_000 or self.rounds % 200 == 0 and time.perf_counter() - self.at > 1.5:
            self.rounds = 200_000  # it stays over, also when the code catches this
            raise Refused("one call of step takes too long")

    def _each(self, things):
        for x in things:
            self._round()
            yield x

    # --- running ---------------------------------------------------------------
    def run(self, code, box, secs, whole, me=None):
        """box, whole: the watched area and the window, in screen pixels. Returns what happened, in words for the model."""
        program = allow(code)
        self.me = [float(v) for v in me] if me and len(me) == 4 else None
        self.zero, one = self.to_screen(0, 0), self.to_screen(100, 0)
        self.scale, self.whole = (one[0] - self.zero[0]) / 100 or 1, whole
        self.box = (max(box[0], whole[0]), max(box[1], whole[1]), min(box[2], whole[2]), min(box[3], whole[3]))
        if self.box[2] - self.box[0] < 8 or self.box[3] - self.box[1] < 8:
            raise Refused("the box lies outside the window")
        start = time.perf_counter()
        room_ = {"__builtins__": BUILTINS, "_round": self._round, "_each": self._each, "_plus": lambda a, b: _sized(a + b), "_times": _times, "_rest": _rest, "path": path, "room": room, "me": self.me or [0.0] * 4, "secs": lambda: time.perf_counter() - start, "print": self.log,
                 **{n: getattr(self, n) for n in ("cells", "snake", "moving", "coming", "gap", "lanes", "share", "find", "color", "press", "hold", "release", "click", "move", "log")}}
        self.at = time.perf_counter()
        exec(program, room_)
        state, end, before, changed, spent, why = {}, start + max(1, min(float(secs or 60), LONGEST)), None, start, 0.0, "the time was up"
        try:
            while (now := time.perf_counter()) < end:
                self.body.check()
                if not self.body.front():
                    why = "another window came to the front"
                    break
                for due in [u for u in self.ups if u[0] <= now]:
                    self.release(due[1])
                self.at, self.now = now, self.grab(self.box)
                if not self.film or now - self.film[-1][0] >= .1:
                    k = max(1, round(self.now.shape[1] / 480))
                    self.film.append((now, self.now[::k, ::k].copy()))
                small = self.now[::9, ::9].tobytes()
                if small != before or not self.pressed:
                    before, changed = small, now
                    self.changed = now
                elif now - changed > FROZEN:
                    why = f"the picture has not changed for {FROZEN} s, so it may be over"
                    break
                self.rounds, self.looks, t = 0, self.looks + 1, time.perf_counter()
                said = room_["step"](state)
                spent += time.perf_counter() - t
                if said is not None and said is not False:
                    why = f"it finished: {str(said)[:200]}"
                    break
                time.sleep(max(0.0, .008 - (time.perf_counter() - now)))
        except Refused:
            raise
        except Over as e:
            why = f"{e}. The snake helper counted {max([k['ate'] for k in self.snakes.values()], default=0)} eaten"
        except (ArithmeticError, LookupError, MemoryError, TypeError, ValueError, NameError, AttributeError, RecursionError) as e:
            line = e.__traceback__
            while line.tb_next and line.tb_next.tb_frame.f_code.co_filename == "reflex":
                line = line.tb_next
            why = f"the code failed with {type(e).__name__}: {str(e)[:150]}" + (f" in line {line.tb_lineno}" if line.tb_frame.f_code.co_filename == "reflex" else "")
        finally:
            for key in list(self.down):
                self.release(key)
        took = time.perf_counter() - start
        self.over = self.changed if why.startswith("the picture has not") else time.perf_counter()
        self.done = why.startswith("it finished")
        self.rate = self.looks / max(took, .001)
        done = ", ".join(f"{k} {n}" for k, n in self.pressed.most_common(8)) or "nothing"
        if not self.done and self.taps:
            done += ". Last keys, in seconds before the end: " + ", ".join(f"{k} {self.over - t:.2f}" for t, k in self.taps[-6:] if t <= self.over)
        if never := sorted(self.sought - self.found):
            done += f". It looked for {' and '.join(never)} and never found any"
        return (f"The reflex ran for {took:.1f} s and ended because {why}. It looked {self.looks} times and pressed {done}."
                + (f" It logged: {self.logged}" if self.logged else ""))

    def strip(self):
        """The last moments as one picture, six in all, each with its time. None when there is nothing to learn from them."""
        times = (1.5, 1.0, .6, .3, .15, 0)
        if self.done or len(self.film) < 3:
            return None
        shots = [min(self.film, key=lambda f: abs(self.over - t - f[0])) for t in times]
        h, w = shots[0][1].shape[:2]
        sheet = Image.new("RGB", (w * 3 + 8, (h + 22) * 2), "white")
        for i, (at, px) in enumerate(shots):
            x, y = i % 3 * (w + 4), i // 3 * (h + 22)
            sheet.paste(Image.fromarray(px), (x, y + 20))
            ImageDraw.Draw(sheet).text((x + 4, y + 4), f"{max(0, self.over - at):.1f} s before the end", fill="black")
        return sheet
