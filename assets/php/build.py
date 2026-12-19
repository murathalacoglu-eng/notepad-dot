"""Regenerate with python assets/php/build.py php-src.tar.gz. Reads stubs only."""
from pathlib import Path
import hashlib
import re
import sys
import tarfile

# PHP 8.4.13. Source https://codeload.github.com/php/php-src/tar.gz/8bcf8ae1b31de9b8d832115d5a24fe1e5f0b500a
archive = Path(sys.argv[1])
if hashlib.sha256(archive.read_bytes()).hexdigest() != "d8933b0547df0be616156cddb54c930447a48d175c9d8d7461028710a88f0bd7":
    raise SystemExit("Expected the pinned PHP 8.4.13 source archive")
folder = Path(__file__).resolve().parent
items = {}
extensions = set("""Zend standard date hash ctype curl fileinfo filter ftp gd gettext iconv intl json
mbstring mysqli openssl pcre pdo pdo_mysql pgsql session simplexml sockets sodium spl sqlite3
xml xmlreader xmlwriter zip zlib bcmath exif tokenizer ldap reflection bz2 calendar""".split())
ident = r'[a-zA-Z_]\w*'
with tarfile.open(archive, 'r:gz') as tar:
    for entry in tar:
        path = entry.name.split('/')[1:]
        if path == ['LICENSE']:
            (folder / 'LICENSE').write_bytes(tar.extractfile(entry).read())
        if len(path) < 2 or not path[-1].endswith('.stub.php'):
            continue
        ext = path[1] if path[0]=='ext' else path[0]
        if ext not in extensions or path[0] not in ('Zend','ext') or 'tests' in path:
            continue
        src = tar.extractfile(entry).read().decode()
        src = re.sub(r'/\*.*?\*/', '', src, flags=re.S)
        src = re.sub(r'#\[[^\]]*\]', '', src)
        src = re.sub(r'(?m)^\s*#.*$', '', src)
        src = re.sub(r'(?m)^\s*//.*$', '', src)
        src = re.sub(r'(?ms)^([ \t\w]*\bfunction +&?\w+\([^{};]*?\))(?=\s*[:;{])',
                     lambda m: ' '.join(m[1].split()), src)
        owner = ''
        namespace = False
        for line in src.splitlines():
            line = ' '.join(line.split())
            if line.startswith('namespace '):
                namespace = line != 'namespace {'
                owner = ''
            if namespace:
                continue
            if line == '}':
                owner = ''
            if m := re.match(r'(?:(?:final|abstract|readonly) )*(?:class|interface) ('+ident+r')\b', line):
                owner = m[1]
                items[owner] = ('class', ext,'','')
            if m := re.match(r'(?:public )?const (?:[\w|?]+ )?('+ident+r')\s*=',line):
                key = (owner+'::' if owner else '')+m[1]
                items[key] = ('const',ext,'','')
            m = re.match(r'((?:(?:public|abstract|final|static) )*)function &?('+ident+r')\((.*)\)(?:: ([^\s{};]+))?\s*(?:\{|;)',line)
            if not m:
                continue
            mods,name,params,returns = m.groups()
            if 'public' in mods and not owner or name.startswith('__') or name.startswith('zend_test'):
                continue
            key = (owner+'::' if owner else '') + name
            kind = 'static' if 'static' in mods else ('method' if owner else 'fn')
            required = []
            for param in params.split(','):
                if '=' in param or '...' in param:
                    break
                if value := re.search(r'\$\w+',param):
                    required.append(value[0])
            sig = '('+params+')'+(': '+returns if returns else '')
            items.setdefault(key,(kind,ext,sig,','.join(required)))
for name in ('file_get_contents','file_put_contents','file_exists','PDO::prepare','mysqli::query','mysqli_connect','str_contains','array_filter','curl_init','session_start','json_encode'):
    if name not in items:
        raise SystemExit('Missing '+name)
out = ['\t'.join([k,*items[k]]) for k in sorted(items,key=str.lower)]
(folder/'php84.tsv').write_text('\n'.join(line.rstrip('\t') for line in out)+'\n',encoding='utf-8',newline='\n')
print('Generated',len(items),'entries')
