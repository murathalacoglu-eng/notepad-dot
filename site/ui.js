const $=selector=>document.querySelector(selector)
const all=selector=>[...document.querySelectorAll(selector)]
const menu=$('#menu')
const toggleMenu=open=>{
  menu.classList.toggle('open',open)
  $('#burger').setAttribute('aria-expanded',String(open))
}
$('#burger').onclick=()=>toggleMenu(!menu.classList.contains('open'))
document.addEventListener('click',e=>{if(!e.target.closest('#burger'))toggleMenu(false)})
document.addEventListener('keydown',e=>{
  if(e.key==='Escape'&&menu.classList.contains('open')){
    toggleMenu(false)
    $('#burger').focus()
  }
})
for(const button of all('[data-file]')){
  button.onclick=()=>{
    for(const tab of all('[data-file]')){
      tab.setAttribute('aria-pressed',String(tab===button))
      $('#sample-'+tab.dataset.file).hidden=tab!==button
    }
    $('#syntax').textContent=button.dataset.type
  }
}
for(const btn of all('[data-length]')){
  btn.onclick=()=>{
    const collapse=btn.getAttribute('aria-expanded')==='true'
    btn.setAttribute('aria-expanded',String(!collapse))
    let row=btn.parentNode
    for(let i=0;i<Number(btn.dataset.length);i++){
      row=row.nextElementSibling
      row.hidden=collapse
    }
  }
}
function normalize(s){
  return s.toLowerCase().normalize('NFD').replace(/\p{M}/gu,'').replaceAll('ı','i')
}
function filter(box,selector){
  if(!$(box))return
  const entries=all(selector).map(el=>[el,normalize(el.textContent+' '+(el.dataset.ext||''))])
  const update=()=>{
    const query=normalize($(box).value.trim()).replace(/^\./,'')
    let count=0
    for(const [el,text] of entries){
      el.hidden=!text.includes(query)
      if(!el.hidden)count++
    }
    $('#none').hidden=count!==0
  }
  $(box).oninput=update
  for(const a of all('a[href^="#"]'))a.addEventListener('click',()=>{$(box).value='';update()})
  update()
}
filter('#filter','[data-ext]')
filter('#search','article section')

const stock=$('.db-sample')
if(stock){
  const note=stock.querySelector('output')
  const initial=note.textContent
  const tr=document.documentElement.lang==='tr'
  const fields=all('.db-sample input')
  for(const input of fields){
    let before
    input.onfocus=()=>{before=input.value;input.select()}
    input.onkeydown=e=>{
      if(e.key==='Escape')input.value=before
      if(e.key==='Escape'||e.key==='Enter')input.blur()
    }
    input.onblur=()=>{
      if(input.value===before)return
      if(!/^\d{1,5}$/.test(input.value)){
        input.value=before
        note.textContent=tr?'0 ile 99999 arasında bir tam sayı girin.':'Enter a whole number from 0 to 99999.'
        return
      }
      input.value=String(Number(input.value))
      input.classList.toggle('changed',input.value!==input.defaultValue)
      note.textContent=input.getAttribute('aria-label')+' · '+before+' → '+input.value
    }
  }
  $('#reset-stock').onclick=()=>{
    for(const input of fields){
      input.value=input.defaultValue
      input.classList.remove('changed')
    }
    note.textContent=initial
  }
}
