import { readFileSync, writeFileSync, mkdirSync, copyFileSync, existsSync } from 'node:fs'
import { marked } from 'marked'
import { renderHome, renderGuide, renderDownloads, languages, faq } from './pages.mjs'

const read = f => readFileSync(f,'utf8').replace(/\r\n/g,'\n')
const out = 'public/'
mkdirSync(out,{recursive:true})
function write(file,body) {
  mkdirSync(out+file.split('/').slice(0,-1).join('/'),{recursive:true})
  writeFileSync(out+file,body)
}
const root = 'https://murathalacoglu-eng.github.io/notepad-dot/'
const repo = 'https://github.com/murathalacoglu-eng/notepad-dot'
const release = JSON.parse(read('release.json'))
if (release.draft || release.prerelease || !/^v\d+\.\d+\.\d+$/.test(release.tag_name)) throw Error('Expected a public stable release')
const v=release.tag_name.slice(1)
function asset(suffix) {
  const name=`NotepadDot-${v}-${suffix}`
  const url=`${repo}/releases/download/v${v}/${name}`
  const a=release.assets.find(a=>a.browser_download_url===url)
  if(!a || !release.assets.some(b=>b.browser_download_url===url+'.sha256') || !/^sha256:[0-9a-f]{64}$/.test(a.digest)) throw Error(name)
  return {url,name,size:(a.size/1048576).toFixed(1)+' MiB',hash:a.digest.slice(7)}
}
const exe=asset('setup.exe'), zip=asset('portable.zip')
const profiles=[...read('../crates/rustdown-gui/src/code/language.rs').split('];')[0].matchAll(/\("([^"]+)", "([^"]+)"\)/g)].slice(2).map(m=>m.slice(1))
const uiLanguages=read('../crates/rustdown-gui/src/i18n.rs').split('pub(crate) const ALL:')[1].split('];')[0].match(/Self::\w+/g).slice(1)
if(!profiles.length || languages.map(l=>'Self::'+l[0]).join()!=uiLanguages.join()) throw Error('Update website language catalog')
const glyphs=JSON.parse(read('node_modules/lucide-static/icon-nodes.json'))
function icon(name) {
  const shapes=glyphs[name]
  if(!shapes) throw Error('Missing icon '+name)
  return `<svg aria-hidden="true" class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">${shapes.map(([tag,attr])=>'<'+tag+' '+Object.entries(attr).map(([k,v])=>k+'="'+v+'"').join(' ')+'/>').join('')}</svg>`
}
for(const font of ['@fontsource-variable/manrope','@fontsource/ibm-plex-mono','lucide-static']) {
  const family=font.split('/').pop(), path='node_modules/'+font+'/'
  copyFileSync(path+'LICENSE',out+family+'-license.txt')
  if(family==='lucide-static') continue
  for(const subset of ['latin','latin-ext']){
    const weight=family==='manrope'?'wght':'400'
    copyFileSync(`${path}files/${family}-${subset}-${weight}-normal.woff2`,out+family+'-'+subset+'.woff2')
  }
}
for(const f of ['theme.css','ui.js','share.png','capture-editor.png']) copyFileSync(f,out+f)
copyFileSync('../assets/icon.png',out+'icon.png')
const source = read('../README.md')
const section = (a,b)=>source.slice(source.indexOf(a),source.indexOf(b,source.indexOf(a)+a.length))
const docs = {
  desktop:read('../docs/masaustu-araclari.md'),
  tasks:read('../docs/gorev-merkezi-kilavuzu.md'),
  editor:read('../docs/editor-kilavuzu.md'),
  code:read('../docs/kod-editoru.md'),
  transfer:section('## FTP/SFTP ile','## SSH terminal'),
  transferEn:section('## FTP, FTPS and','## FTP/SFTP ile'),
  shortcuts:section('## Keyboard shortcuts','## Command line'),
  cli:section('## Command line','## Build from source'),
  everyday:section('## Markdown, logs','## Türkçe'),
  coding:section('## Code editor','## Large file editor').replace(/^\*\*Kodu biçimlendirin\.\*\*.*$/m,''),
  big:section('## Large file editor','## FTP, FTPS'),
  encoding:section('| Family · Aile','## Multi-cursor undo')
}
const md = s=>marked.parse(s.replace(/^# .*\n/m,'').replace(/^## .*?\n/,'').replaceAll('](docs/',']('+repo+'/tree/main/docs/').replaceAll('](Yazim.txt)',']('+repo+'/blob/main/docs/Yazim.txt)').replaceAll('](kod-ornekleri/)',']('+repo+'/tree/main/docs/kod-ornekleri/)').replaceAll('](editor-kilavuzu.md)','](#text)')).replaceAll('<table>','<div class="table-scroll"><table>').replaceAll('</table>','</table></div>').replaceAll('<h2>','<h3>').replaceAll('</h2>','</h3>')
const paths={tr:['','kilavuz/','indir/'],en:['en/','en/guide/','en/download/']}
const urls=[]
const data={name:'Notepad.',alternateName:'Notepad Dot',publisher:{'@type':'Organization',name:'Como Teknoloji',url:'https://como.tr/'},url:root,softwareVersion:v,operatingSystem:'Windows 10, Windows 11',processorRequirements:'x64',applicationCategory:'DeveloperApplication',isAccessibleForFree:true,license:repo+'/blob/main/LICENSE',downloadUrl:exe.url,installUrl:root+'indir/',image:root+'share.png',inLanguage:languages.map(l=>l[1]),offers:{'@type':'Offer',price:'0',priceCurrency:'USD'},sameAs:[repo,'https://como.tr/notepad-dot'],featureList:['Private network inventory and CSV import','Quick Search with Alt+Space','Screenshot editor with native-resolution clipboard output','Color picker, ruler, Windows OCR and clipboard history','Scheduled database backups, Git projects and Windows CMD','Local Markdown notes and encrypted application backup','Cell-level autosave and schema review','Connection detail copy controls','SQLite, MySQL, MariaDB and PostgreSQL workspace','SQL editor and table designer','RDP and VNC taskbar windows, browser tabs, VNC monitor selection, cursor and encoding presets','Optional upload on save for linked FTP, FTPS and SFTP folders','Open the matching remote folder from the local sidebar','Quick find with Ctrl+F','Offline PHP 8.4 completion','Code formatting with Alt+F6','Split editor views','File name search in subfolders','Dockable sidebars and two-way file transfers','Direct FTP, FTPS and SFTP saves','Reveal a tab in its folder','Shortcut browser','Multiline CMD paste preview','Audio and video in the Windows player','Code folding','Multi-cursor editing','Large file editing','SSH','SFTP','FTPS','FTP','Remote image and PDF previews','Markdown preview','Bilingual spell check','PDF export']}
const webLogo=`<img src="/notepad-dot/icon.png" width="36" height="36" alt="">Notepad<span>.</span>`
for (const lang of ['tr','en']){
  const tr=lang==='tr', t=(a,b)=>tr?a:b, other=t('en','tr')
  const [home,guide,download]=paths[lang].map(p=>'/notepad-dot/'+p)
  const items=[
    [home+'#features',t('Özellikler','Features')],[home+'#languages',t('Diller','Languages')],
    [guide,t('Kullanım kılavuzu','User guide')],[home+'#faq',t('SSS','FAQ')]
  ]
  const titles=[
    t('Notepad. (Notepad Dot) | Windows için ücretsiz kod ve metin editörü','Notepad. (Notepad Dot) | Free Windows text and code editor'),
    t('Notepad. kullanım kılavuzu | DB, ağ envanteri, kod ve SSH','Notepad. user guide | DB, network inventory, code and SSH'),
    t('Notepad. indir | Windows 10 ve 11 için ücretsiz EXE ve ZIP','Download Notepad. | Free Windows 10 and 11 installer and portable ZIP')
  ]
  const descriptions=[
    t(`Como Teknoloji’nin ücretsiz Windows editörü Notepad Dot ile kod yazın, SQL çalıştırın, 1 GB günlükleri düzenleyin ve yerel ağ envanteri tutun. 12 arayüz dili, ${profiles.length} kod profili.`,`Write code, run SQL, edit 1 GB logs and manage local network inventory with Notepad Dot, a free Windows editor from Como Teknoloji. 12 interface languages and ${profiles.length} code profiles.`),
    t('Notepad. ile SQL, veritabanı yönetimi, çoklu imleç, FTP ve SFTP, SSH terminali, Markdown, karakter kodlaması ve büyük dosya düzenlemeyi adım adım öğrenin.','Learn how to run SQL, edit database tables, use multiple cursors, use FTP and SSH, export Markdown, recover text encodings and edit large files in Notepad.'),
    t(`Notepad. ${v} sürümünü GitHub’dan ücretsiz indirin. Windows x64 kurulum dosyası, taşınabilir ZIP, SHA-256 değerleri ve kurulum adımları.`,`Get Notepad. ${v} for Windows x64 from GitHub. Compare the installer and portable edition, verify SHA-256 checksums and follow setup instructions.`)
  ]
  for(const [i,render] of [renderHome,renderGuide,renderDownloads].entries()){
    const url=root+paths[lang][i], title=titles[i], description=descriptions[i]
    const alt=paths[other][i],content=render({t,tr,lang,home,guide,download,repo,v,exe,zip,profiles,icon,md,docs})
    if (i===2) for(const file of [exe,zip]){
      if (!content.includes('Get-FileHash .\\'+file.name+' -Algorithm SHA256') || !content.includes('gh attestation verify .\\'+file.name+' ')) throw Error('Invalid verification command for '+file.name)
    }
    urls.push(url)
    const schema={'@context':'https://schema.org','@graph':[
      {'@type':'SoftwareApplication','@id':root+'#app',...data,description:descriptions[0]},
      {'@type':i===1?'TechArticle':'WebPage',name:title,description,url,inLanguage:lang,about:{'@id':root+'#app'}},
      ...i===0?[{'@type':'FAQPage',mainEntity:faq(t).map(([name,text])=>({'@type':'Question',name,acceptedAnswer:{'@type':'Answer',text}}))}]:[]
    ]}
    write(paths[lang][i]+'index.html',`<!doctype html>
<html lang="${lang}"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title><meta name="description" content="${description}">
<link rel="canonical" href="${url}">
${['tr','en','x-default'].map(l=>`<link rel="alternate" hreflang="${l}" href="${root+paths[l==='en'?'en':'tr'][i]}">`).join('\n')}
<meta name="robots" content="index,follow,max-image-preview:large">
<meta property="og:type" content="website"><meta property="og:locale" content="${t('tr_TR','en_US')}"><meta property="og:title" content="${title}"><meta property="og:description" content="${description}"><meta property="og:url" content="${url}"><meta property="og:image" content="${root}share.png"><meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="/notepad-dot/icon.png"><link rel="stylesheet" href="/notepad-dot/theme.css">
<script type="application/ld+json">${JSON.stringify(schema).replaceAll('<','\\u003c')}</script>
<script defer src="/notepad-dot/ui.js"></script></head>
<body><a class="skip" href="#main">${t('İçeriğe geç','Skip to content')}</a>
<header><div class="wrap bar"><a href="${home}" class="logo">${webLogo}</a>
<nav id="menu">${items.map(([link,label])=>`<a href="${link}">${label}</a>`).join('')}<a class="mobile" href="${repo}">GitHub ↗</a></nav>
<div class="right"><a class="git" href="${repo}">${icon('git-branch')}GitHub</a>
<a class="lang" lang="${other}" hreflang="${other}" href="/notepad-dot/${alt}" aria-label="${t('English','Türkçe')}">${icon('globe')} ${other.toUpperCase()}</a>
<a class="btn small" href="${download}">${icon('download')}${t('İndir','Download')}</a>
<button type="button" id="burger" aria-controls="menu" aria-expanded="false" aria-label="${t('Menü','Menu')}">${icon('menu')}</button></div></div></header>
<main id="main">${content}</main>
<footer><div class="wrap foot"><div><a class="logo" href="${home}">${webLogo}</a><p>© Como Teknoloji · <a href="${repo}/blob/main/LICENSE">${t('MIT lisansı','MIT license')}</a></p></div>
<div>${items.map(([link,label])=>`<a href="${link}">${label}</a>`).join('')}</div><div><a href="${repo}">GitHub ↗</a><a href="${repo}/releases">${t('Sürüm notları','Release notes')}</a><a href="${repo}/issues">${t('Sorun bildir','Report an issue')}</a><a href="https://como.tr/notepad-dot">Como Teknoloji ↗</a></div></div></footer></body></html>`)
  }
}
write('sitemap.xml',`<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${urls.map(url=>'<url><loc>'+url+'</loc></url>').join('\n')}</urlset>`)
write('product.json',JSON.stringify({...data,profiles,exe,zip,urls},null,2))
write('llms.txt',`# Notepad. (Notepad Dot)

> Free MIT-licensed Windows 10 and 11 x64 editor from Como Teknoloji. Source and releases on GitHub. Version ${v}.

## Reference
- [Product overview](${root}en/): code, text, Markdown and 1 GiB log editing, SSH, FTP, FTPS and SFTP.
- [User guide](${root}en/guide/): workflows, keyboard shortcuts, supported formats and limitations.
- [Downloads](${root}en/download/): installer, portable ZIP and checksums.
- [Türkçe tanıtım](${root})
- [Türkçe kullanım kılavuzu](${root}kilavuz/)
- [Machine-readable release and profile data](${root}product.json)
- [Official releases](${repo}/releases/latest)
- [Como Teknoloji product page](https://como.tr/notepad-dot)
- [Source and license](${repo})

## Coverage
The DB panel supports SQLite, MySQL, MariaDB and PostgreSQL. Group connections, run SQL, design tables and edit cells with F2. Existing cell edits save automatically when you leave the cell. Bulk pastes, inserts, deletes and schema changes require review. See the [database quick start](${root}en/guide/#database).
Drag one local folder to an FTP, FTPS or SFTP directory. Upload once is the default. Link local folder enables one-way upload on save while the app is open. Local saves overwrite remote files, and local deletions leave remote copies intact by default. Each linked folder has a separate option to permanently delete matching remote files. Click a linked folder to browse its remote path. Ctrl+F opens Find at the upper right with the query selected.
Type file_ in PHP and press Tab to insert a function and step through its required arguments. The offline PHP 8.4 catalog includes 1,751 functions. Alt+F6 formats the selection or document in supported languages. Project symbol search runs on demand. Split views show two files side by side.
The [network inventory](${root}en/guide/#network) organizes devices by site, imports CSV reports and tracks changes on authorized local networks. Local inventory storage is unencrypted.
[Desktop tools](${root}en/guide/#desktop-tools) include area capture with Shift+F2, a ruler, a color picker, local OCR and clipboard history. Ctrl+C copies a selection as lossless PNG and bitmap at its original pixel dimensions.
[Tasks](${root}en/guide/#tasks) manages scheduled MySQL and MariaDB backups, Git projects and Windows CMD scripts.
Alt+Space opens Quick Search. Ctrl+Shift+Space opens code and SQL suggestions. Quick Access groups Windows programs, shortcuts and folders. Filter by type, sort by name or extension, move multiple entries, or undo removal without deleting the target files. RDP and VNC open in separate taskbar windows by default. Web consoles open in tabs. VNC provides per-host encoding and cursor preferences, monitor selection and text clipboard controls. Embedded browsing requires WebView2 Runtime.
Ctrl+Shift+F searches local file names in subfolders. Dock local folders and FTP/SFTP on opposite sides to drag files between them. Ctrl+S saves edited FTP, FTPS and SFTP files to their original destinations after a change check. Double-click a saved tab to reveal it in the sidebar. F1 opens the searchable shortcut browser. CMD supports multiline paste with review. Audio and video use the default Windows player.
${languages.length} interface languages: ${languages.map(a=>a[0]).join(', ')}.
${profiles.length} code and configuration profiles plus text and Markdown. Built-in syntax diagnostics cover PHP, SQL, JavaScript, TypeScript, TSX, Python, HTML, CSS, XML and JSON. Large files use section editing at 8 MiB. Full-file tools are limited in this mode.
`)
// Public ownership token restricted by IndexNow to the project path.
const key='a5c3642339034b889599d5b6a7d64e21'
write(key+'.txt',key)
for(const url of urls) {
  const html=read(out+url.slice(root.length)+'index.html')
  for(const [,target] of html.matchAll(/(?:src|href)="([^"]+)"/g)){
    const link=new URL(target,url)
    if(link.origin!==new URL(root).origin) continue
    if(!link.href.startsWith(root))throw Error(target)
    const file=out+link.pathname.slice('/notepad-dot/'.length)+(link.pathname.endsWith('/')?'index.html':'')
    if (!existsSync(file) || (link.hash && !read(file).includes('id="'+link.hash.slice(1)+'"'))) throw Error(url+' → '+target)
  }
}
console.log('Verified internal links for '+urls.length+' pages of Notepad. '+v)
