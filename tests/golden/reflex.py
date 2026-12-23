"""Writes crates/reflex/tests/golden/: what reflex.py does with many small programs, on made-up pictures and with a clock of its own, so that every run comes out the same.
reflex.py                    the files of the repo
reflex.py wide <folder> <n>  n times as many, for a check by hand (DIVE_WIDE=<folder> cargo test -p dive-reflex)"""
import itertools, json, os, random, re, shutil, subprocess, sys, tempfile, warnings
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))
warnings.simplefilter("ignore")
import numpy as np
import reflex


class Clock:
    """Goes on by 20 ms with every picture."""
    t = 100.0
    def perf_counter(self): return self.t
    def sleep(self, s): self.t += s
clock = reflex.time = Clock()

W, H = 200, 100
def scene(i):
    """The same as scene() in tests/golden.rs."""
    p = np.full((H, W, 3), 255, np.uint8)
    p[40:60, 100:120] = (230, 30, 30)
    x = 180 - i * 3 % 180
    p[70:90, x:x + 12] = (83, 83, 83)
    p[5:5 + i % 20, 20:30] = (40, 200, 60)
    p[62:64, 0:200] = (0, 0, 0)
    p[10:30, 150:170] = (199, 123, 59)
    return p
class Body:
    def __init__(self): self.did = []
    def key(self, k, down): self.did.append(f"{k} {'down' if down else 'up'} {clock.t:.3f}")
    def click(self, x, y): self.did.append(f"click {x:.3f} {y:.3f} {clock.t:.3f}")
    def move(self, x, y): self.did.append(f"move {x:.3f} {y:.3f} {clock.t:.3f}")
    def check(self): pass
    def front(self): return True


def run(code, secs=.3, me=None, scale=1.0):
    clock.t, n, b = 100.0, [0], Body()
    def grab(box): clock.t += .02; n[0] += 1; return scene(n[0])
    r = reflex.Reflex(grab, b, lambda x, y: (float(x) * scale + 0, float(y) * scale + 0), [(0, 0, 9, 9)])
    try: told = r.run(code, (0, 0, W, H), secs, (0, 0, W, H), me)
    except (reflex.Refused, SyntaxError, RuntimeError, TypeError, NameError, ValueError, LookupError, ArithmeticError, AttributeError) as e: told = f"! {e}"
    return PLAIN.sub(r"\1", told), b.did
def short(told):
    """Only what differs, for the many one-liners."""
    a, b = "The reflex ran for 0.0 s and ended because ", ". It looked 1 times and pressed nothing."
    return told[len(a):-len(b)] if told.startswith(a) and told.endswith(b) else told
PLAIN = re.compile(r"np\.float64\(([^()]*)\)")  # gap() hands out numbers of numpy, which only show when they are written in a list. Rust gives plain ones
def value(expr): return [expr, short(run(f"def step(s): return str({expr})")[0])]

ZOO = ["None", "True", "0", "1", "-7", "3", "123456789012345678901234567890", "-99999999999999999999999", "9223372036854775807", "0.0", "2.5", "-1.5", "1e300", "0.1", "3.0", "float('inf')", "float('nan')", "''", "'a'", "'left'", "'5'", "'äö'", "[]", "[1,2,3]", "[3,'a']",
       "(1,)", "(3,4)", "()", "{}", "{'a':1}", "{1,2}", "{2,3,4}", "set()", "range(5)", "range(9,1,-3)", "int", "len", "{'a':1}.keys()", "{'a':1,'b':2}.items()", "{1:2}.values()", "..."]
SPECS = ["", "d", "5", "<5", ">5", "^6", "=6", "05", "+", " ", "+d", ",", "_", ",d", ".2f", ".0f", "8.3f", "+.1f", "08.2f", ",.2f", ".1%", "%", "e", ".2e", "E", "g", ".3g", ".3", ".10", "G", "x", "X", "#x", "b", "#b", "o", "#o", "c", "s", "5s", ".2s", "*^9", "0>4", "z.1f", "n", "_x", "_b", ",x", "<05", "09,", "012,.1f", "q", "5.", ".", "1.2.3", "#.0f", "#g", "#.3g", "^+9.2f", "10d", "-", "ä<4", "=+5", "%d", "08", "0=8", ">08", "-5", "é", ",,", ",_"]
FLOATS = ["0.5", "1.5", "-2.5", "0.125", "2.675", "1e16", "1e15", "123456789012345680.0", "1e-4", "1e-5", "0.00012345", "1/3", "2/3", "100/3", "1e22", "1e23", "5e-324", "1.7976931348623157e308", "-0.0", "1234567.891", "0.1+0.2", "9.995", "99.95", "0.045", "15.0", "150.0", "1250.0", "-1250.0", "1e308*10"]
TEXTS = ["'12'", "' 12 '", "'-3'", "'+4'", "'1_000'", "'1__0'", "'_1'", "'1_'", "''", "' '", "'12.5'", "'1e3'", "'.5'", "'5.'", "'.'", "'inf'", "'-Infinity'", "'nan'", "'0x10'", "'abc'", "'1 2'", "'٣'", "'1e'", "'e1'", "'1_0.5'", "'++1'", "'0b11'", "'007'", "'1e999'", "'\\n7\\t'", "'infinit'", "'99999999999999999999'"]
CALLS = """abs(-3)|abs(-2.5)|abs(True)|abs('a')|abs()|abs(1,2)|abs(x=1)|min(3,1,2)|min([])|min()|min([],default=4)|min(1,2,default=3)|max('a','b')|max([1,5,3])|max([(1,2),(1,3)])|max({'a':3,'b':2})|max([1,'a'])|max(['a',1])|min(5)|max([3,-9,4],key=abs)|max([3,9],key=None)|min([1,2],kex=3)
max(range(5),key=lambda x:-x)|max(x*2 for x in [1,2])|sum([1,2,3])|sum([0.1]*10)|sum([1,2.5,3])|sum([1e16,1.0,-1e16])|sum([],5)|sum([[1],[2]],[])|sum(['a'])|sum(['a'],'')|sum(5)|sum()|sum([1],2,3)|sum([1],start=2)|sum([True,True])|sum([0.1,0.2,0.3])|sum([0.1,1,0.2,2,0.3])|sum([1e100,1.0,-1e100])|sum([1,None])|sum([1.5,None])|sum({1,2,3})|sum({'a':1}.values())|sum([(1,),(2,)],())
len([1,2])|len('äb')|len(5)|len()|len({1:2})|len(range(3,9,2))|len(None)|len(x for x in [1])|round(2.5)|round(3.5)|round(-2.5)|round(2.567,1)|round(5,2)|round(1234,-2)|round(1250,-2)|round(1350,-2)|round(-1250,-2)|round('a')|round()|round(1,2,3)|round(1.5,None)|round(float('nan'))|round(float('inf'))|round(1e20)|round(2.5,'a')|round(number=2.4)|round(1.25,1)|round(1234.5678,-2)|round(1e300,2)|round(0.05,1)|round(55.5,-1)|round(45.0,-1)|round(True)
sorted([3,1,2])|sorted([3,1,2],reverse=True)|sorted('hello')|sorted([(2,'b'),(1,'z'),(2,'a')])|sorted([3,'a'])|sorted(['a',3])|sorted([1,2,None])|sorted([None,1,2])|sorted([2,1,'a'])|sorted([1,2,3,4,'a',0])|sorted(5)|sorted()|sorted([1],2)|sorted([-3,2,-1],key=abs)|sorted([1],foo=2)|sorted({3,1,2})|sorted({'b':1,'a':2})|sorted([1,2,3,4],key=lambda x:x%2)|sorted([1,2,3,4],key=lambda x:x%2,reverse=True)|sorted([0.5,1,True])|sorted([[2],[1,5],[1]])|sorted([1,2],key=5)
list(reversed([1,2,3]))|list(reversed('abc'))|list(reversed(range(4)))|list(reversed((1,2)))|list(reversed({'a':1,'b':2}))|reversed({1,2})|reversed(5)|reversed()|list(reversed({'a':1}.items()))|list(enumerate('ab'))|list(enumerate('ab',5))|list(enumerate('ab',start=2))|enumerate()|enumerate(5)|enumerate([],'a')|list(zip([1,2],'ab'))|list(zip([1,2,3],'ab'))|list(zip())|sum([1],x=1,start=3)|sum([1],2,start=3)|round(1,number=2)|round(1,2,x=3)|enumerate(x=3,start=1)|enumerate([1],iterable=1)|enumerate([1],1,start=3)|sorted(5,x=1)|sorted(key=1)|enumerate()|list(zip([1]))|zip(5)|zip([1],5)|list(zip([1,2],'a',strict=True))|list(zip('a',[1,2],strict=True))|list(zip('ab','ab','a',strict=True))|list(zip([1],[2],strict=True))
int()|int(3.9)|int(-3.9)|int('12')|int('z',36)|int('0x1f',16)|int('0b101',0)|int('012',0)|int('12',1)|int(1.5,10)|int(None)|int([])|int(1,2,3)|int(x=3)|int(True)|int('1f',16)|int(base=10)|int('9'*30)|float()|float(3)|float('2.5')|float(None)|float([1])|float(1,2)|float(x=1)|str()|str(5)|str([1,'a'])|str(1,2)|str(object=5)|str(1.0)|bool()|bool([])|bool('a')|bool(1,2)|bool(x=1)
list()|list('ab')|list(5)|list(1,2)|list({1:2})|list(range(3))|tuple([1,2])|tuple()|tuple(5)|tuple(1,2)|set([1,1,2])|set()|set(5)|set([[1]])|set(1,2)|set('a')|dict()|dict(a=1,b=2)|dict([(1,2),(3,4)])|dict([(1,2,3)])|dict([1])|dict(5)|dict({'a':1},b=2)|dict(1,2)|dict(['ab','cd'])|dict([[1,2]],a=3)|dict([[[],2]])|any([0,1])|any([])|any(5)|all([1,0])|all([])|all(x>0 for x in [1,2])|any()|all(1,2)
isinstance(1,int)|isinstance(True,int)|isinstance(1,bool)|isinstance(1.0,(int,float))|isinstance('a',str)|isinstance(1,5)|isinstance(1)|isinstance(1,range)|isinstance(None,int)|isinstance([],list)|isinstance((),tuple)|isinstance(1,int|str)|isinstance(None,int|None)|isinstance([],list[int])|isinstance(1,(int,5))|isinstance(1,('a',int))|isinstance({}, dict)|isinstance(1,())
range(5)|range(1,5)|range(5,1,-1)|list(range(5,1,-2))|range()|range(1,2,3,4)|range('a')|range(2.5)|range(1,2,0)|len(range(300000))|range(300000)|range(10**2)|range(None)|range(True)|range(stop=5)|range(99999999999999999999)|len(range(0,2000000,10))|range(0,2000000,10)|range(0,2000001,10)|5 in range(9)|2.0 in range(3)|2.5 in range(3)|'a' in range(3)|range(3)==range(0,3)|range(0)==range(2,1)|range(1,9,20)==range(1,2)|range(9)[2]|range(9)[-1]|range(9)[9]|range(9)[2:5]|range(9)[::-1]|range(9)['a']|hash(1)|range(9).index(4)|range(9).index(44)|range(9).count(3)|range(9).count(33)|range(9).index('a')|range(0,9,2).index(4)|range(0,9,2).index(4.0)
path((0,0),(2,2),set(),5,5)|path((0,0),(0,0),set(),5,5)|path((0,0),(3,0),{(1,0),(1,1)},4,4)|path((0,0),(3,0),{(1,0),(1,1),(1,2),(1,3)},4,4)|path((0,0),(1,0),{(1,0)},4,4)|path([0,0],[1,1],[(1,0)],4,4)|path((0.0,0),(2,0),set(),4,4)|path((0,0),(9,9),set(),4,4)|path((0,0),(2,0),set(),4)|path((0,0),(2,0),set(),4,4,4)|path((0,0),(2,0),[[1,0]],4,4)|path(1,2,set(),4,4)|path((0,),(2,0),set(),4,4)|path('ab',(2,0),set(),4,4)|path((-1,0),(2,0),set(),4,4)|path((0,0),(1.0,1.0),set(),4,4)|path((0,0),(2,0),None,4,4)|path((0,0),(2,0),set(),4,rows=2)|path((0,0),(2,0),set(),3.5,2)|path((0,0),(1,0),set(),'a',2)|path(start=(0,0),goal=(1,0),blocked=(),cols=3,rows=3)|path((0,0),(1,1,1),set(),3,3)
room((0,0),set(),4,4)|room((0,0),{(1,0),(0,1)},4,4)|room((0,0),[(1,0)],4,4)|room((0,0),set(),4)|room(0,set(),4,4)|room((0,0,0),set(),4,4)|room((5,5),set(),4,4)|room([0,0],set(),4,4)|room((0,0),{(1,0):1},3,3)
share(0,0,200,100,'white')|share(100,40,120,60,'red')|share(0,0,0,0,'red')|share(0,0,200,100,'brown')|share(0,0,200,100,'orange')|share(0,0,200,100,'crimson')|share(0,0,200,100)|share(0,0,200,100,5)|share('a',0,200,100,'red')|share(None,0,200,100,'red')|share('0',0,200,100,'red')|share(0,0,float('nan'),1,'red')|share(0,0,float('inf'),1,'red')|share(-50,-50,500,500,'red')|share(x0=0,y0=0,x1=200,y1=100,color='red')|share(0,0,200,100,'red',5)|share(1,2,color='red')
color(110,50)|color(0,0)|color(-5,900)|color(1)|color('a',2)|color(160,20)|color(5,63)|find('red')|find('red',0,0,200,100)|find('red',105,45,115,55)|find('green')|find('white')|find('orange')|find('brown')|find('blue')|find()|find('red',0)|find('red',0,0,50,50)|find('gray',0,0,200,100,500)|find('red',least='a')|find('blue',least='a')|find('red',0,0,200,100,30,5)|find('mauve')|find(['red'])|find(None)|find('red',least=0)|find('black',least=1)|find('red',150,60,100,40)|find('red',foo=1)|find('red','a',0,1,1)|find(color='red')|find('red',least=10**9)|find('red',least=None)
moving('red')|moving('gray',0,65,200,95)|moving('teal')|coming('gray',0,65,200,95,50)|coming('red',0,0,200,100,50)|coming('gray',0,65,200,95)|coming('gray',0,65,200,95,'a')|coming('gray',0,65,200,95,5,'sideways')|coming('gray',0,65,200,95,5,3)|lanes('red',0,0,200,100,5)|lanes('red',0,0,200,100,0)|lanes('red',0,0,200,100,99)|lanes('red',0,0,200,100,2.9)|lanes('red',0,0,200,100,'x')|lanes('red','a',0,200,100,2)|lanes('red',0,0,200,100)|lanes('red',100,0,100,100,3)|lanes('red',200,100,0,0,3)|lanes('black',0,0,200,61,3)|lanes('orange',100,0,200,100,4)
gap('red',0,0,200,100)|gap('blue',0,0,200,100)|gap('red',90,30,130,70)|gap('red',90,35,130,58)|gap('red',0,0,200)|gap('red','a',0,200,100)|gap('red',200,100,0,0)|gap('orange',140,0,180,40)|cells(0,0,200,100,2,2)|cells(0,0,200,100,0,1)|cells(0,0,200,100,1,'a')|cells(0,0,200,100,2.7,1)|len(cells(0,0,200,100,99,99))|cells(0,0,200,100,2)|cells(100,40,120,60,1,1)|cells('a',0,1,1,1,1)|cells(-10,-10,10,10,2,2)
snake(0,0,200,100,10,5)|snake(0,0,200,100,10,5,'blue','red')|snake(0,0,200,100,10,5,'red','green')|snake(0,0,200,100,10,5,'red','gray')|snake(0,0,200,100,0,5,'red','gray')|snake(0,0,200,100,10,5,'pinkish','red')|snake(0,0,200,100,90,90,'red','gray')|snake(0,0,200,100,10)|snake(0,0,200,100,'a',5)|snake(0,0,200,100,10,5,'gray','orange')
press('left')|press('Left')|press('ArrowUp')|press(' ')|press('enter')|press(5)|press(55)|press(None)|press()|press('a','b')|press('')|press('ä')|press(key='a')|hold('a')|release('a')|hold('f1')|release('zz')|click(110,50)|click(5,5)|click(300,5)|click(-1,5)|click('a',1)|click(1)|click(None,None)|click(150.4,50.6)|click(x=100,y=20)|move(50,60)|move(500,60)|secs()|secs(1)|log('a')|log()|log('a',1,[2])|print('a',end='')|print('x',5)|log(what=1)
me|me[0]|step|foo|foo()|math.pi|(1)()|'a'()|None()|[1](0)|(lambda x:x)(5)|(lambda x:x)()|(lambda x,y=2:(x,y))(1)|(lambda *a,**k:(a,k))(1,2,c=3)|(lambda x:x)(1,2)|(lambda x:x)(y=1)|(lambda x:x)(1,x=2)|(lambda *,k:k)()|(lambda *,k,j:k)()|(lambda *,k:k)(1)|(lambda *,k:k)(1,k=2)|(lambda x,/:x)(x=1)|(lambda a,b,c:0)()|(lambda a,b:0)()|(lambda a,b=1,c=2:0)(1,2,3,4)|(lambda:0)(1)|(lambda a:0)(*[1,2])|(lambda a:a)(*[7])|(lambda a:a)(**{'a':7})|(lambda a:a)(**{1:7})|(lambda a:a)(**5)|(lambda a:a)(*5)|len(*5)|len(**5)|(lambda a:a)(a=1,**{'a':2})|(lambda **k:k)(**{'a':2},b=3)
-'a'|-None|+[]|not []|-True|+True|-(-9223372036854775807-1)|not 'a'|-2.5|+2.5|--3|[]+[]|1 if [] else 2|1 and 0 or 5|[] or {}|0 and x|1 < 2 < 3|1 < 2 > 5|3 > 2 == 2|1 < 'a'|1 == 1.0 == True|'a' < 'b' < 'c'|x if 0 else 3|[*'ab',*[1]]|[*5]|{**{'a':1},'b':2}|{**5}|(*[1,2],)|{*'aa'}|{1:2,1:3}|{[]:1}|{(1,[]):1}|{{}:1}|{1:1,1.0:2,True:3}|(1,)|((1,2),3)|'a' 'b'|'\\x41\\n\\'\\u00e4'|r'\\d'|'''a
b'''
[1,2,3][1]|[1,2,3][-1]|[1,2,3][3]|[1,2,3][-4]|[1,2,3]['a']|[1,2,3][1.0]|[1,2,3][True]|[1,2,3][99999999999999999999]|[1,2,3][:2]|[1,2,3][::-1]|[1,2,3][::0]|[1,2,3]['a':]|[1,2,3][-2:]|[1,2,3][5:]|[1,2,3][2:1]|[1,2,3,4,5][::2]|[1,2,3,4,5][-1:-4:-2]|[1,2,3][None:None]|(1,2)[2]|(1,2)['a']|(1,2)[0:1]|'abc'[1]|'äbc'[0]|'abc'[5]|'abc'['a']|'abc'[1:]|'äöü'[::-1]|{'a':1}['a']|{'a':1}['b']|{'a':1}[[]]|{1:2}[1.0]|{(1,2):3}[1,2]|{1}[0]|5[0]|None[0]|len[0]|int[0]|list[int]|dict[str,int]|(lambda:0)[0]|{'a':1}[1:2]|[1,2,3][99999999999999999999:]|{'a':1}.items()[0]|range(5)[1:3][0]
[x for x in range(5)]|[x for x in range(5) if x%2]|[x*y for x in [1,2] for y in [3,4]]|{x for x in 'aab'}=={'a','b'}|{x:x*x for x in range(3)}|[x for x in 5]|[x for x in None]|(x for x in 5)=='a'|[y for x in [[1],[2]] for y in x]|[[j for j in range(i)] for i in range(3)]|[a for a,b in [(1,2),(3,4)]]|[a for a,b in [(1,2,3)]]|[x for x in [1,2,3] if x>1 if x<3]|sum(x for x in range(4))|list(x for x in 'ab')|[(lambda:x)() for x in range(3)]|[f() for f in [lambda:x for x in range(3)]]|[x for x in [1,2] if (y:=x)]|(y:=5)+y|[y:=1,y]|{'a':1 for a in [1]}|[s for s in [1]]|[1/x for x in [1,0]]|list(1/x for x in [1,0])|[z for x in [1]]|sorted(x for x in [2,1])|max((x,-x) for x in [1,2])
1 in [1,2]|1.0 in [1]|3 not in (1,2)|'a' in 'cat'|1 in 'cat'|'a' in {'a':1}|[] in {1:1}|[] in {1}|{1} in {1}|1 in 5|1 in None|None in [None]|(1,2) in {(1,2)}|1 in (x for x in [1])|'a' in {'a':1}.keys()|('a',1) in {'a':1}.items()|1 in {'a':1}.values()|'' in ''|1 is 1|None is None|None is not None|True is 1|[] is []|'a' is 'a'
{1,2}|{2,3}|{1,2}<={1,2,3}|{1,2}<{1,2}|{1,2}=={2,1}|{1}<[1]|{'a':1}=={'a':1.0}|{'a':1,'b':2}=={'b':2,'a':1}|[1,[2]]==[1,[2]]|[1,2]<[1,3]|[1,2]<[1,2,0]|(1,'a')<(1,2)|(1,'a')<(2,2)|[1]==(1,)|{'a':1}<{'a':2}|1=='1'|None==0|None<1|{1:2}.keys()=={1}|{1:2}.keys()|{1:2}.items()|{1:2}.values()|{1:2}.keys()&{1,5}|{1:2}.keys()|{1:2}.keys()-[1]|{1:2}.keys()&5|{1:2}.items()|{'a':1}|{'a':1}|{'b':2}|{'a':1}|[('b',2)]
f'{1}'|f'{1:>5}|'|f'{1.5:.2f}'|f'{"a"!r}'|f'{"ä"!a}'|f'{5!s:>4}'|f'{1=}'|f'{ 1 + 1 = }'|f'{1=:>4}'|f'{{}}'|f'{[1,2]}'|f'{None}'|f'{None:5}'|f'{[1]:5}'|f'a{1}b{2}c'|f'{1:{2}}'|f'{3.14159:{"."}{2}f}'|f'{1:{99}}'|f'{1:100}'|f'{1:0100}'|f'{1:{100}}'|f'{1:{1000-1}}'|f'{"x":{s100}}'|'a' f'{1}' 'b'|f'{{1}}{2}'|f'{"a" "b"}'|f'{(lambda x: x)(3)}'|f'{1:}'|f'{1.0}'|f'{True}'|f'{True:d}'|f'{1:{"d"}}'|f'{x}'|f'{"%d"}'|f'{1:.99f}'
's'.index('s')|'abc'.index('c',1)|'abc'.index('a',1)|'abc'.index('z')|'abc'.index(1)|'aaa'.count('a')|'aaa'.count('aa')|'abc'.count('')|'abab'.count('b',2)|'abab'.index('b',-1)|'äbä'.index('ä',1)|''.count('')|'a'.count()|'a'.index()|'a'.index(1,2,3,4)|'a'.upper()|'a'.count|[].append|(1,2,1).count(1)|(1,2,1).index(1,1)|(1,2).index(5)|(1,2).index(2,0,1)|(1,2).append(3)|().count()|(1).count(1)|None.get('a')|{}.append(1)|[].add(1)|[].get(0)|{1}.get(1)|[].popleft()|list.append|dict.get({'a':1},'a')|list.count([1,1],1)|str.count('aa','a')|int.count(1)|list.append()|list.append(5,1)|dict.get|[1].copy() == [1]|len.count|(lambda:0).count
""".replace("\n", "|").split("|")
CALLS = [c for c in CALLS if c.strip()]
# the | above also cuts expressions that have one inside, so those stand here
CALLS += """5%0|-7%0|5//0|5/0|5%False|5.0%0|5//0.0|(10**30)%0|(10**30)//0|f'{2**31:c}'|f'{2**63:c}'|f'{1114112:c}'|f'{-1:c}'|{}.pop([])|{}.pop([],3)|{1:2}.pop([],3)|sum([1],strt=2)|sum(start=2)|sum(iterable=[1])|round(number=2.5)|round(2.567,ndigits=1)|round(x=1)
round(1,ndigits=1,x=2)|enumerate()|list(enumerate(iterable='ab',start=3))|enumerate(start=3)|enumerate('a',x=3)|enumerate('a',1,2)|list(zip('ab','cd',strict=True))|list(zip('ab','c',strict=True))|list(zip('a','cd',strict=True))|zip('a',x=1)|list(zip())|sum([1],x=1,start=3)|sum([1],2,start=3)|round(1,number=2)|round(1,2,x=3)|enumerate(x=3,start=1)|enumerate([1],iterable=1)|enumerate([1],1,start=3)|sorted(5,x=1)|sorted(key=1)|enumerate()|str(object=5)|str(x=5)|str(5,6)|str()|sorted([1],revers=True)
sorted(iterable=[1])|min([1],ke=abs)|max(1,2,ke=abs)|len(obj=[1])|abs(number=1)|list(iterable=[1])|tuple(x=1)|set(x=1)|range(1,step=2)|int('5',base=8)|int(5,base=8)|int('5',bas=8)|float(x='1')|bool(x=1)|bool(1,2)|isinstance(1,cls=int)|reversed(x=[1])|any(x=[1])|all([1],[2])|dict([],[])|dict(5,a=1)""".replace("\n", "|").split("|")
CALLS += ["'''a\nb'''", "{1,2}|{2,3}", "{1,2}|[3]", "{1,2}&{2,3}", "{1,2}^{2,3}", "{1,2}-{2,3}", "{'a':1}|{'b':2}", "{'a':1}|[('b',2)]", "{1:2}.keys()|{5}", "{1:2}.keys()|[7,1]", "{1:2}.keys()^{1,5}", "{5}-{1:2}.keys()", "int|None", "int|str|int", "int|int", "int|5", "isinstance(1,int|str)", "isinstance(None,int|None)", "f'{1:>5}|'", "None|None", "1|2", "True|False", "5&3", "5^3", "-5&0xff", "1.0|2", "1<<3", "~5", "2**3", "1@2", "list[int]|None", "{1:2}.keys()|(x for x in [3])", "{1:2}.keys()|5", "123456789012345678901234567890|1", "-123456789012345678901234567890&255"]

PROGRAMS = open(os.path.join(HERE, "reflex_programs.txt"), encoding="utf-8").read().split("\n=====\n")

def battery(n, seed):
    """Values against each other, numbers as text, and calls of methods."""
    r, out = random.Random(seed), []
    pairs = [f"{a}{op}{b}" if a[-1] != "." else f"{a} {op}{b}" for a, b in itertools.product(ZOO, ZOO) for op in ("+", "-", "*", "/", "//", "%", " | ", " & ", " ^ ", "<", "<=", ">", ">=", "==", "!=", " in ")]
    out += r.sample(pairs, min(len(pairs), 1500 * n))
    numbers = [z for z in ZOO if z not in ("int", "len")] + FLOATS
    formats = [f"f'{{{v if v[0] != '{' else ' ' + v}:{s}}}'".replace("''", '""') for v in ("None", "True", "0", "-7", "12345", "123456789012345678901234567890", "'left'", "[1]", *FLOATS) for s in SPECS if "'" not in v]
    formats += [f"f'{{\"left\":{s}}}'" for s in SPECS]
    out += r.sample(formats, min(len(formats), 700 * n))
    out += [f"round({v},{k})" for v in FLOATS for k in (-3, -2, -1, 0, 1, 2, 3, 15)] + [f"{v}" for v in numbers] + [f"[{v}]" for v in FLOATS]
    out += [f"int({t})" for t in TEXTS] + [f"float({t})" for t in TEXTS] + [f"int({t},{b})" for t in TEXTS[:12] + ["'0x10'", "'0b11'", "'zz'"] for b in (0, 2, 16, 36)] + [f"int({v})" for v in FLOATS]
    for _ in range(150 * n):
        x = r.choice((r.uniform(-1000, 1000), r.gauss(0, 1) * 10 ** r.randint(-30, 30), r.randint(-9999, 9999) / r.choice((2, 4, 8, 10, 100, 1000))))
        out += [repr(x), f"round({x!r},{r.randint(-2, 6)})", f"f'{{{x!r}:.{r.randint(0, 8)}{r.choice('fegG%')}}}'", f"{x!r}/{r.randint(1, 999)}", f"{x!r}%{r.choice((7, -7, 0.3, 2.5))}", f"{x!r}//{r.choice((7, -7, 0.3, 2.5))}"]
        a, b = r.randint(-10 ** r.randint(1, 30), 10 ** r.randint(1, 30)), r.choice((-1, 1)) * r.randint(1, 10 ** r.randint(1, 25))
        out += [f"{a}{op}{b}" for op in (" + ", " - ", " * ", "/", "//", "%", "&", "|", "^", " < ", "==")][r.randint(0, 3)::3]
        t = tuple(r.choice((r.randint(-30, 30), r.randint(-10 ** 20, 10 ** 20), r.uniform(-9, 9), None, True)) for _ in range(r.randint(0, 5)))
        out += [f"{{{', '.join(repr(r.choice((r.randint(-40, 40), (r.randint(0, 20), r.randint(0, 20)), round(r.uniform(-5, 5), 2)))) for _ in range(r.randint(1, 12)))}}}", f"set([{t}, 1, {t[:2]}, 0.5, 7])"]
    for _ in range(200 * n):  # methods with odd arguments
        of = r.choice(("[3,1,2]", "[1,'a',(2,)]", "{'a':1,'b':2}", "{1:2}", "{3,1,4}", "{(1,2),(0,5)}", "'banana'", "(1,2,1)", "[]", "{}", "set()"))
        m = r.choice("append pop get items keys values add remove discard clear index count insert sort reverse update setdefault copy union difference".split())
        args = ",".join(r.choice(("1", "'a'", "0", "-1", "None", "[1,2]", "(1,2)", "{'a':5}", "{1,2}", "2.0", "'n'", "9", "()", "[(5,6)]")) for _ in range(r.choice((0, 1, 1, 1, 2, 2, 3))))
        out.append(f"(lambda a: (a.{m}({args}), a))({of})")
    return [e for e in dict.fromkeys(out) if "0x" not in e or "'" in e or "&0xff" in e]

def sets(n, seed):
    """Sets that grow, shrink and are combined, since a reflex can see their order."""
    r, out = random.Random(seed), []
    for _ in range(n):
        thing = lambda: r.choice((lambda: r.randint(-50, 300), lambda: (r.randint(0, 20), r.randint(0, 14)), lambda: (r.randint(0, 20), r.randint(0, 14)), lambda: r.randint(0, 40) / 4))()
        some = lambda k: [thing() for _ in range(k)]
        lines = [f"a = set({some(r.choice((0, 3, 8, 30, 90)))})", f"b = set({some(r.choice((0, 2, 6, 25)))})"]
        for _ in range(r.randint(2, 9)):
            lines.append(r.choice((lambda: f"a.add({thing()})", lambda: f"a.discard({thing()})", lambda: "if a: a.pop()", lambda: "a = a | b", lambda: "a = a - b", lambda: "a = a & b", lambda: "a = a ^ b", lambda: "b = a.copy()", lambda: f"a.update({some(4)})", lambda: "a.update(b)",
                                   lambda: f"b = {{x for x in a if x != {thing()}}}", lambda: f"a = a.union({some(3)}, b)", lambda: f"a = a.difference({some(5)})", lambda: "for x in list(a)[::2]: a.remove(x)", lambda: f"for x in {some(12)}: a.add(x)", lambda: "a = b.union(a)", lambda: "b.clear()"))())
        out.append("def step(s):\n    " + "\n    ".join(lines) + "\n    for i in range(0, 25): log(list(a)[i*7:i*7+7])\n    return str(len(a))")
    return out

def programs(n, seed):
    """Random programs with loops, functions and mistakes in them."""
    r = random.Random(seed)
    names = "abcde"
    def ex(d):
        if d <= 0 or r.random() < .25: return r.choice((r.choice(names), r.choice(names), str(r.randint(-9, 20)), "2.5", "'k'", "[]", "s", "None", "(1, 2)"))
        return r.choice((lambda: f"({ex(d-1)} {r.choice(('+', '-', '*', '//', '%', '/', '<', '==', '>', 'and', 'or', 'in'))} {ex(d-1)})", lambda: f"[{ex(d-1)}, {ex(d-1)}]", lambda: f"{r.choice(('len', 'str', 'abs', 'int', 'sorted', 'sum', 'max', 'list', 'bool'))}({ex(d-1)})", lambda: f"{ex(d-1)}[{ex(d-1)}]",
            lambda: f"[{r.choice(names)} for {r.choice(names)} in {ex(d-1)} if {ex(d-1)}]", lambda: f"({ex(d-1)} if {ex(d-1)} else {ex(d-1)})", lambda: f"{r.choice(names)}.{r.choice(('get', 'pop', 'append', 'index', 'count', 'copy'))}({ex(d-1)})", lambda: f"(lambda {r.choice(names)}: {ex(d-1)})({ex(d-1)})", lambda: f"{{{ex(d-1)}: {ex(d-1)}}}", lambda: f"f'{{{ex(0).replace(chr(39), chr(34))}}}'", lambda: f"f({ex(d-1)})", lambda: f"not {ex(d-1)}"))()
    def st(d, pad):
        p = "    " * pad
        return r.choice((lambda: f"{p}{r.choice(names)} = {ex(2)}", lambda: f"{p}{r.choice(names)} = {ex(2)}", lambda: f"{p}{r.choice(names)} {r.choice(('+', '-', '*'))}= {ex(1)}", lambda: f"{p}log({ex(2)})", lambda: f"{p}log({r.choice(names)}, {r.choice(names)})", lambda: f"{p}s[{ex(1)}] = {ex(1)}", lambda: f"{p}{r.choice(names)}, {r.choice(names)} = {ex(1)}, {ex(1)}",
            lambda: f"{p}if {ex(1)}:\n" + bl(d-1, pad+1) + (f"\n{p}else:\n" + bl(d-1, pad+1) if r.random() < .5 else ""), lambda: f"{p}for {r.choice(names)} in {r.choice((f'range({r.randint(0, 5)})', ex(1)))}:\n" + bl(d-1, pad+1) + r.choice(("", f"\n{p}    if {ex(1)}: break", f"\n{p}    continue")), lambda: f"{p}try:\n" + bl(d-1, pad+1) + f"\n{p}except:\n" + bl(d-1, pad+1) + (f"\n{p}finally:\n" + bl(d-1, pad+1) if r.random() < .3 else ""),
            lambda: f"{p}def f({r.choice(names)}=1):\n" + bl(d-1, pad+1) + f"\n{p}    return {ex(1)}", lambda: f"{p}del {r.choice(names)}", lambda: f"{p}while len(s) < {r.randint(1, 5)}:\n" + bl(d-1, pad+1) + f"\n{p}    s[len(s) + 100] = 1"))() if d > 0 else f"{p}log({ex(1)})"
    bl = lambda d, pad: "\n".join(st(d, pad) for _ in range(r.randint(1, 3)))
    return ["def f(x): return x\ndef step(s):\n    a = 1; b = [3, 4]; c = {'k': 2}; d = 'text'\n    if len(s) > 40: return 'full'\n" + "\n".join(st(3, 1) for _ in range(r.randint(2, 6))) + "\n    if s: return 'end ' + str(a)\n    s['n'] = 0" for _ in range(n)]

BROKEN = open(os.path.join(HERE, "reflex_broken.txt"), encoding="utf-8").read().split("\n=====\n")
BROKEN += ["", " \n ", "def step(s):\0 pass", "\ufeffdef step(s): pass", "def step(s):\r\n    a = 1\r\n    b = \r\n", "def step(s):\r    return 1", "def step(s):\r    a = (\r", "\fdef step(s): pass", "def step(s):\f pass", "def step(s):\n\tif s:\n\t    a = 1\n\t\tb = 2", "def step(s):\n    a = '\r\n'", "def step(s): return '" + "x" * 5000,
           "def step(s): return " + "(" * 90 + "1" + ")" * 90, "def step(s): return " + "(" * 201 + "1" + ")" * 201, "def step(s): return " + "-" * 80 + "1", "def step(s):\n" + "".join(" " * i + "if s:\n" for i in range(1, 25)) + " " * 25 + "pass", "def step(s):\n" + "".join(" " * i + "if s:\n" for i in range(1, 110)) + " " * 110 + "pass",
           "```python\ndef step(s): return (\n```", "\n\n\ndef step(s): return (", "def step(s): return 1\u00a0+ 2", "def step(s): return 1\u200b", "def \u0141\u00f3d\u017a(s): pass\ndef step(s): return \u2126", "def step(s): \u540d = 1; return \u540d\u5b57", "def step(s): return '\U0001f600", "def step(s): return \U0001f600", "def step(s): return '\\ud800'", "def step(s): return '\U0001f600\\x'"]
def spoiled(n, seed):
    """Good programs with one word lost, doubled, changed or misplaced."""
    r, out = random.Random(seed), []
    for _ in range(n):
        t = re.findall(r"\w+|\n *|[ ]+|'[^'\n]*'|[^\w\s]", r.choice(PROGRAMS))
        i = r.randrange(len(t))
        r.choice((lambda: t.pop(i), lambda: t.insert(i, t[i]), lambda: t.insert(i, r.choice(t)), lambda: t.__setitem__(i, r.choice(t)), lambda: t.insert(i, r.choice("()[]{}:,.='\"*! "))))()
        out.append("".join(t))
    return out
def allowed(code):
    try: reflex.allow(code); return "fine"
    except (reflex.Refused, SyntaxError) as e: return str(e)

def hexed(text): return " at 0x" in text or "object>" in text or "of <reflex" in text  # addresses are never the same
def write(folder, name, data):
    with open(os.path.join(folder, name), "w", encoding="utf-8", newline="\n") as f: json.dump(data, f, ensure_ascii=False, indent=0, separators=(",", ":"))
    print(name, len(data))

if __name__ == "__main__":
    if os.environ.get("PYTHONHASHSEED") != "1" and len(sys.argv) < 5:  # the order of texts in a set changes with every start of Python, so only what comes out the same twice is of use
        a = sys.argv[1:] or ["wide", os.path.join(HERE, "..", "..", "crates", "reflex", "tests", "golden"), "1"]
        runs = [tempfile.mkdtemp() for _ in range(6)]
        for s, d in enumerate(runs, 1): subprocess.run([sys.executable, __file__, "wide", d, a[2], "go"], env={**os.environ, "PYTHONHASHSEED": str(s)}, check=True, stdout=subprocess.DEVNULL)
        for f in ("values.json", "programs.json", "broken.json", "colors.json"):
            first, *others = (json.load(open(os.path.join(d, f), encoding="utf-8")) for d in runs)
            os.makedirs(a[1], exist_ok=True); write(a[1], f, [x for x, *y in zip(first, *others) if all(o == x for o in y)] if isinstance(first, list) else first)
        for d in runs: shutil.rmtree(d)
        sys.exit()
    folder, n = (sys.argv[2], int(sys.argv[3])) if len(sys.argv) > 1 else (os.path.join(HERE, "..", "..", "crates", "reflex", "tests", "golden"), 1)
    os.makedirs(folder, exist_ok=True)
    write(folder, "values.json", [v for v in map(value, dict.fromkeys(CALLS + battery(n, n))) if not hexed(v[1])])
    r = [[c, k, *run(c, secs=1.5, me=(10, 40, 30, 60), scale=k)] for c in PROGRAMS + sets(40 * n, n) + programs(150 * n, n) for k in ((1.0, .5) if any(w in c for w in ("find(", "moving(", "lanes(", "cells(", "coming(")) else (1.0,))]
    write(folder, "programs.json", [v for v in r if not hexed(v[2])])
    write(folder, "broken.json", [[c, allowed(c)] for c in BROKEN + spoiled(200 * n, n)])
    grid = np.stack(np.meshgrid(*[np.arange(256, dtype=np.uint8)] * 3, indexing="ij"), -1).reshape(-1, 3)
    kinds, total = reflex.names(grid).astype(np.uint64), 0
    with np.errstate(over="ignore"): total = int(((kinds + 1) * (np.arange(len(kinds), dtype=np.uint64) * np.uint64(0x9E3779B97F4A7C15) + 1)).sum())
    write(folder, "colors.json", {"count": np.bincount(kinds.astype(int), minlength=12).tolist(), "sum": str(total), "manual": reflex.MANUAL, "names": list(reflex.NAMES), "limits": [float(reflex.LONGEST), float(reflex.FROZEN)]})
