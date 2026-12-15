#!/usr/bin/env python3
"""Random key sequences through the real Vim and through vim_test --run. Prints
the cases where they differ, as lines for tests/vim_cases.txt.

  tests/vim_fuzz.py BUILD/ide_vim_test [--seed N] [--count N] [--len N] [--ja]
"""
import os, random, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.argv, args = sys.argv[:1], sys.argv[1:]
ns = {'__file__': os.path.join(HERE, 'vim_golden.py')}
exec(compile(open(os.path.join(HERE, 'vim_golden.py')).read().replace("\nmain()\n", "\n"), 'g', 'exec'), ns)
run_vim, esc, unesc = ns['run_vim'], ns['esc'], ns['unesc']

exe = args.pop(0)
seed, count, length, ja = 1, 300, 6, False
while args:
    a = args.pop(0)
    if a == '--seed': seed = int(args.pop(0))
    elif a == '--count': count = int(args.pop(0))
    elif a == '--len': length = int(args.pop(0))
    elif a == '--ja': ja = True
rnd = random.Random(seed)

TEXTS = [
    "foo bar baz\nqux quux corge\n\ngrault (garply) waldo\n  fred plugh xyzzy\nthud\n",
    "a(b[c]{d}e)f  \n\tindented line\n\nlast one here\n",
    "one, two; three.\n  four\n\n\nfive six\nseven\n",
    "{\n    x = 1;\n    y = (2 + 3);\n}\n\"quoted text\" and 'single'\n",
]
JA = [
    "これは テスト です。\n漢字ひらがなカタカナabc\n\nＡＢＣ def\n「かっこ」の中\n",
    "あいう えお\nかきく\n\n日本語 text 混在\n  字下げ\n",
]
MOTIONS = ['h','l','j','k','w','W','b','B','e','E','0','^','$','gg','G','%','{','}','fa','fe','to','Fo',';',',','ge','_','+','-','2w','3l','2j','2b']
TEXTOBJ = ['iw','aw','iW','aW','ip','ap','i(','a(','i{','a{','i[','a[','i"','a"',"i'",'2iw']
OPS = ['d','c','y','>','<','gU','gu','g~']
SIMPLE = ['x','X','D','J','p','P','~','.','u','dd','yy','cc','>>','<<','S','s','C','Y','gJ','xp','ddp','yyp','r.','rx','gUU','3x','2dd','2J']
INSERTS = ['i','a','I','A','o','O']
WORDS = ['xy','a b','Q','あい','z.z']
VIS = ['v','V']

def key():
    r = rnd.random()
    if r < 0.30: return rnd.choice(MOTIONS)
    if r < 0.52: return rnd.choice(OPS) + rnd.choice(MOTIONS + TEXTOBJ)
    if r < 0.72: return rnd.choice(SIMPLE)
    if r < 0.84: return rnd.choice(INSERTS) + rnd.choice(WORDS) + '<Esc>'
    if r < 0.94: return rnd.choice(VIS) + rnd.choice(MOTIONS + TEXTOBJ) + rnd.choice(['d','y','c','>','U','~','J','<Esc>']) + (rnd.choice(WORDS) + '<Esc>' if False else '')
    return rnd.choice(['/foo<CR>','/e<CR>','n','N','*','#',':%s/o/0/g<CR>',':s/a/b/<CR>',':2<CR>',':$<CR>'])

bad = 0
for i in range(count):
    text = rnd.choice(JA if ja and rnd.random() < 0.7 else TEXTS)
    keys = ''.join(key() for _ in range(rnd.randint(1, length))) + '<Esc>'
    # c, S, s, C need text and an Escape to leave Insert mode.
    keys = keys.replace('c<Esc>', 'c<Esc>')
    vtext, vl, vc = run_vim('/usr/bin/vim', text, keys)
    r = subprocess.run([exe, '--run', esc(text), keys], capture_output=True, text=True, timeout=20)
    if r.returncode != 0:
        print('CRASH', repr(keys), repr(text), r.returncode); bad += 1; continue
    lines = r.stdout.split('\n')
    mine_pos = lines[0].split()
    mine_text = unesc(lines[1])
    if mine_text != vtext or mine_pos != [vl, vc]:
        bad += 1
        print('DIFF keys=%r text=%r\n   vim : %r %s:%s\n   mine: %r %s:%s' % (keys, text, vtext, vl, vc, mine_text, mine_pos[0], mine_pos[1]))
print('%d cases, %d differ (seed %d)' % (count, bad, seed))
