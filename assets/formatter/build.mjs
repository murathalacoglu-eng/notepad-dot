// npm ci --ignore-scripts && npm run build. Only these fixed scripts enter the binary.
import {build} from 'esbuild'
import {readFileSync as read, writeFileSync as write, readdirSync} from 'node:fs'
import {gzipSync} from 'node:zlib'
const packages = new Set()
const entries = {
  base: 'import * as p from "prettier/standalone"; globalThis.prettier = p',
  php: 'import "php-parser";', // replaced with the upstream standalone build below
  xml: 'import xml from "@prettier/plugin-xml"; globalThis.xml = xml',
  sql: 'import {format} from "sql-formatter"; globalThis.sql = format',
  emmet: 'import expand from "emmet"; globalThis.expand = expand',
}
for(const key of ['babel','estree','typescript','html','postcss','yaml','graphql']) {
  entries[key] = 'import plugin from "prettier/plugins/'+key+'"; globalThis.'+key+' = plugin'
}
for(const [name, contents] of Object.entries(entries)) {
  let code
  if(name==='php'){
    packages.add('@prettier/plugin-php')
    packages.add('php-parser')
    code=read('node_modules/@prettier/plugin-php/standalone.js')
  } else {
    const result=await build({stdin:{contents,resolveDir:process.cwd()},bundle:true,
       platform:'browser',target:'es2020',write:false,minify:true,metafile:true,
       define:{'process.env.NODE_ENV':'"production"'}})
    for(const path of Object.keys(result.metafile.inputs)){
      const pkg=path.match(/^node_modules\/((?:@[^/]+\/)?[^/]+)/)?.[1]
      if(pkg) packages.add(pkg)
    }
    code=result.outputFiles[0].contents
  }
  write(name+'.js.gz',gzipSync(code,{level:9}))
}
const notices=[]
for(const pkg of [...packages].sort()){
  const dir='node_modules/'+pkg+'/'
  const meta=JSON.parse(read(dir+'package.json'))
  const license=readdirSync(dir).find(p=>/^licen[cs]e(\..*)?$/i.test(p))
  console.log(pkg,meta.version,license)
  if(!license) throw Error(pkg)
  notices.push(pkg+' '+meta.version+'\n'+read(dir+license,'utf8').trim())
}
write('LICENSES.txt',notices.join('\n\n')+'\n')
