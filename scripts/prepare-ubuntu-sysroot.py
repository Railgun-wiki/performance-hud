#!/usr/bin/env python3
"""Build an unprivileged Ubuntu Noble ARM64 development sysroot from official .deb files.
No maintainer scripts are executed. Download checksums and versions are recorded for audit.
"""
import argparse, concurrent.futures, hashlib, json, lzma, os, re, shutil, subprocess, urllib.request
from pathlib import Path
BASE='https://ports.ubuntu.com/ubuntu-ports/'
SEEDS=['libwebkit2gtk-4.1-dev','libgtk-3-dev','libsoup-3.0-dev','libdbus-1-dev','libxdo-dev','libc6-dev','libgcc-13-dev']

def fetch(url):
    for attempt in range(4):
        try:
            with urllib.request.urlopen(url,timeout=90) as r: return r.read()
        except Exception:
            if attempt==3: raise

def version_key(version):
    return [(1,int(s)) if s.isdigit() else (0,s.replace('~','\x00')) for s in re.split(r'(\d+)',version)]

def ar_members(data):
    if not data.startswith(b'!<arch>\n'): raise ValueError('Not a Debian archive')
    pos=8
    while pos+60<=len(data):
        h=data[pos:pos+60];size=int(h[48:58]);name=h[:16].decode().strip().rstrip('/');pos+=60
        yield name,data[pos:pos+size];pos+=size+(size%2)

def main():
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('--output',default='build/ubuntu-24.04-arm64');args=ap.parse_args()
    root=Path(args.output).resolve();root.mkdir(parents=True,exist_ok=True);cache=root.parent/'ubuntu-package-cache';cache.mkdir(exist_ok=True)
    packages={};providers={}
    for suite in ['noble','noble-updates','noble-security']:
        for component in ['main','universe']:
            relative=f'dists/{suite}/{component}/binary-arm64/Packages.xz';path=cache/(suite+'-'+component+'.xz')
            print('Index',suite,component,flush=True)
            if not path.exists():path.write_bytes(fetch(BASE+relative))
            for block in lzma.decompress(path.read_bytes()).decode().split('\n\n'):
                fields={};current=None
                for line in block.splitlines():
                    if line.startswith(' ') and current:fields[current]+=' '+line.strip()
                    elif ': ' in line:current,value=line.split(': ',1);fields[current]=value
                name=fields.get('Package')
                if not name or 'Filename' not in fields:continue
                if name not in packages or version_key(fields['Version'])>version_key(packages[name]['Version']):packages[name]=fields
    for name,p in packages.items():
        for provided in p.get('Provides','').split(','):
            match=re.match(r'\s*([\w.+-]+)',provided)
            if match:providers.setdefault(match[1],name)
    selected={};pending=SEEDS.copy()
    while pending:
        name=pending.pop()
        if name in selected:continue
        if name not in packages:name=providers.get(name,name)
        if name not in packages:raise RuntimeError('Missing dependency '+name)
        p=packages[name];selected[name]=p
        for group in (p.get('Pre-Depends','')+','+p.get('Depends','')).split(','):
            alternatives=[re.match(r'\s*([\w.+-]+)',a) for a in group.split('|')]
            names=[m[1] for m in alternatives if m]
            if not names:continue
            candidate=next((n for n in names if n in packages or n in providers),None)
            if not candidate:raise RuntimeError(f'No candidate for {group} ({name})')
            pending.append(candidate)
    print(f'Downloading {len(selected)} packages',flush=True)
    def download(item):
        name,p=item;path=cache/Path(p['Filename']).name
        if not path.exists() or hashlib.sha256(path.read_bytes()).hexdigest()!=p['SHA256']:path.write_bytes(fetch(BASE+p['Filename']))
        if hashlib.sha256(path.read_bytes()).hexdigest()!=p['SHA256']:raise RuntimeError('Checksum mismatch '+name)
        print('Verified',name,flush=True);return name,path
    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool: downloads=dict(pool.map(download,selected.items()))
    for name,path in sorted(downloads.items()):
        for member,data in ar_members(path.read_bytes()):
            if member.startswith('data.tar'):
                # Ubuntu archives contain root-relative symlinks; tar extracts them without following targets.
                compression = ['--zstd'] if member.endswith('.zst') else ['-J'] if member.endswith('.xz') else ['-z'] if member.endswith('.gz') else []
                subprocess.run(['tar',*compression,'--no-same-owner','--no-same-permissions','-xf','-','-C',str(root)],input=data,check=True)
                break
    # Noble is usr-merged. Maintainer scripts/base-files normally create these aliases;
    # archive-only extraction must provide them before interpreting libc linker scripts.
    for alias in ('lib','lib64','bin','sbin'):
        source=root/alias; destination=root/'usr'/alias
        destination.mkdir(parents=True,exist_ok=True)
        if source.is_dir() and not source.is_symlink():
            shutil.copytree(source,destination,dirs_exist_ok=True,symlinks=True)
            shutil.rmtree(source)
        if not source.exists() and not source.is_symlink(): source.symlink_to('usr/'+alias)
    # Make root-relative symlinks relocatable, so host pkg-config/linker cannot escape the sysroot.
    for directory,dirs,files in os.walk(root,followlinks=False):
        for name in dirs+files:
            path=Path(directory)/name
            if path.is_symlink():
                target=os.readlink(path)
                if target.startswith('/'):
                    path.unlink();path.symlink_to(os.path.relpath(root/target.lstrip('/'),path.parent))
    manifest=[{k:p[k] for k in ('Package','Version','Architecture','Filename','SHA256')} for _,p in sorted(selected.items())]
    (root/'hud-sysroot-manifest.json').write_text(json.dumps(manifest,indent=2))
    print('Ready:',root,flush=True)
if __name__=='__main__':main()
