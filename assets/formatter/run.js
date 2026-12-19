// Executed in a worker-owned offline QuickJS realm. No host functions or module loader.
// Source and preferences are function arguments, never interpolated into scripts.
globalThis.console = {log(){}, warn(){}, error(){}, debug(){}, info(){}}
// The PHP plugin normally searches for composer.json. Never expose the disk.
globalThis.process = { cwd:()=>"/", env:{} }
globalThis.fs = { existsSync:()=>false }
globalThis.path = { join:()=>"/", dirname:()=>"/", parse:()=>({root:"/"}) }
globalThis.structuredClone ??= value => JSON.parse(JSON.stringify(value))
globalThis.formatBuffer = async function (text, parser, {width, tabs, columns, semi, singleQuote}, dialect) {
  if(parser === "sql") return sql(text, {language:dialect, tabWidth:width, useTabs:tabs,
    keywordCase:"upper", linesBetweenQueries:1})
  if(parser === "emmet" || parser === "emmet-css") {
    return expand(text, {type:parser==="emmet"?"markup":"stylesheet", options:{
      "output.indent":tabs?"\t":" ".repeat(width),
      "output.field":(i,value)=>"«"+(value||"")+"»"
    }})
  }
  const plugins = ["babel","estree","typescript","html","postcss","yaml","graphql","xml"]
    .map(key=>globalThis[key]).filter(Boolean)
  if(parser==="php") plugins.push(prettierPlugins.php)
  const options={parser, plugins, tabWidth:width, useTabs:tabs, printWidth:columns, semi, singleQuote,
    trailingComma:"es5", endOfLine:"lf", htmlWhitespaceSensitivity:"css",
    xmlWhitespaceSensitivity:"strict", embeddedLanguageFormatting:"auto"}
  return prettier.format(text,options)
}
