#!/usr/bin/env python3
"""Writes tests/vim_golden.txt: every case of tests/vim_cases.txt run through the
real Vim (vim -es), with the text and the cursor it leaves. The IDE's tests
compare against that file, so Vim itself is only needed to regenerate it.

  tests/vim_golden.py [--vim /usr/bin/vim] [--only NAME]
"""
import os, re, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))

def unesc(s):
    out, i = [], 0
    while i < len(s):
        if s[i] == '\\' and i + 1 < len(s):
            out.append({'n': '\n', 't': '\t', '\\': '\\'}.get(s[i + 1], s[i + 1]))
            i += 2
        else:
            out.append(s[i]); i += 1
    return ''.join(out)

def esc(s):
    return s.replace('\\', '\\\\').replace('\n', '\\n').replace('\t', '\\t')

def vim_keys(keys):
    out, i = [], 0
    names = {'<Esc>': '\\<Esc>', '<CR>': '\\<CR>', '<BS>': '\\<BS>', '<Tab>': '\\<Tab>', '<lt>': '<'}
    while i < len(keys):
        if keys[i] == '<':
            j = keys.find('>', i)
            if j > 0:
                tok = keys[i:j + 1]
                if tok in names:
                    out.append(names[tok]); i = j + 1; continue
                if re.fullmatch(r'<C-[a-zA-Z]>', tok):
                    out.append('\\<C-' + tok[3].upper() + '>'); i = j + 1; continue
        c = keys[i]
        out.append('\\' + c if c in '\\"' else c)
        i += 1
    return ''.join(out)

def run_vim(vim, text, keys):
    with tempfile.TemporaryDirectory() as d:
        open(os.path.join(d, 'in.txt'), 'w', encoding='utf-8').write(text)
        parts = ''.join('execute "normal! %s"\n' % vim_keys(k) for k in keys.split('<Sync>'))
        script = ('set encoding=utf-8\nset nojoinspaces\nedit! in.txt\ncall cursor(1,1)\n' + parts +
                  "call writefile([line('.') . ' ' . col('.')], 'cur.txt')\n"
                  'write! out.txt\nqa!\n')
        open(os.path.join(d, 's.vim'), 'w', encoding='utf-8').write(script)
        env = dict(os.environ, LC_ALL='en_US.UTF-8', LANG='en_US.UTF-8')
        subprocess.run([vim, '-es', '-u', 'NONE', '-i', 'NONE', '-N', '-S', 's.vim'], cwd=d, env=env,
                       stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=20)
        out = open(os.path.join(d, 'out.txt'), encoding='utf-8').read()
        line, col = open(os.path.join(d, 'cur.txt')).read().split()
        return out, line, col

def main():
    vim, only = '/usr/bin/vim', None
    args = sys.argv[1:]
    while args:
        a = args.pop(0)
        if a == '--vim': vim = args.pop(0)
        elif a == '--only': only = args.pop(0)
    rows = []
    for raw in open(os.path.join(HERE, 'vim_cases.txt'), encoding='utf-8'):
        raw = raw.rstrip('\n')
        if not raw or raw.startswith('#'): continue
        f = raw.split('\t')
        while len(f) < 4: f.append('')
        name, text, keys, flags = f[:4]
        if only and name != only: continue
        out, line, col = run_vim(vim, unesc(text), keys)
        rows.append('\t'.join([name, text, keys, flags, esc(out), line, col]))
    if not only:
        open(os.path.join(HERE, 'vim_golden.txt'), 'w', encoding='utf-8').write('\n'.join(rows) + '\n')
        print(len(rows), 'cases written')
    else:
        print('\n'.join(rows))

main()
