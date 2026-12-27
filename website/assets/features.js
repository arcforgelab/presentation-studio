'use strict'
const get=id=>document.getElementById(id)
const query=get('query'),clearButton=get('clear'),menu=get('sections')
const compact=matchMedia('(max-width:900px)')
const sections=[...document.querySelectorAll('#entries section')].map(section=>{
  const link=menu.querySelector('[href="#'+section.id+'"]')
  const badge=document.createElement('span')
  badge.setAttribute('aria-hidden','true')
  link.append(badge)
  const title=section.querySelector('h2').textContent
  const entries=[...section.querySelectorAll('article')].map(item=>{
    const heading=item.querySelector('h3'),permalink=document.createElement('a')
    permalink.href='#'+item.id
    permalink.textContent=heading.textContent
    heading.replaceChildren(permalink)
    const searchText=[title,heading.textContent,item.querySelector('p').textContent,item.dataset.terms].join(' ')
    return {item,text:normalize(searchText)}
  })
  return {section,entries,badge,link}
})
const total=sections.reduce((n,s)=>n+s.entries.length,0)
function normalize(text){
  return text.normalize('NFKC').toLowerCase().replaceAll('ё','е').replace(/[^a-zа-я0-9]+/g,' ').trim()
}
function updateMenu(){
  get('back-to-search').hidden=!compact.matches||get('catalog').getBoundingClientRect().top>-220
  let first=null
  for(const {section} of sections){
    if(section.hidden)continue
    first??=section
    if(section.getBoundingClientRect().top<innerHeight*.25)first=section
  }
  for(const {section,link} of sections){
    if(section===first)link.setAttribute('aria-current','location')
    else link.removeAttribute('aria-current')
  }
}
function setLayout(){
  menu.open=!compact.matches
}
function filter(changeURL){
  const input=query.value.trim().slice(0,120)
  const terms=normalize(input).split(' ').filter(Boolean)
  let matches=0
  for(const {section,entries,link,badge} of sections){
    let number=0
    for(const {item,text} of entries){
      item.hidden=!terms.every(word=>text.includes(word))
      if(!item.hidden)number++
    }
    section.hidden=link.hidden=!number
    section.classList.toggle('first',number>0&&!matches)
    badge.textContent=number
    matches+=number
  }
  document.body.classList.toggle('filtering',terms.length>0)
  get('empty').hidden=matches!==0
  menu.hidden=!matches
  get('count').textContent=terms.length?'Найдено '+matches+' из '+total:'Всего инструкций — '+total
  clearButton.hidden=!query.value
  if(changeURL){
    const url=new URL(location.href)
    if(input)url.searchParams.set('q',input)
    else url.searchParams.delete('q')
    url.hash=''
    history.replaceState(null,'',url)
  }
  updateMenu()
}
function clear(){
  query.value=''
  filter(true)
  query.focus()
}
function restore(){
  query.value=(new URL(location.href).searchParams.get('q')||'').slice(0,120)
  filter(false)
  const target=get(location.hash.slice(1))
  if(target?.closest('[hidden]')){
    query.value=''
    filter(false)
    const url=new URL(location.href)
    url.searchParams.delete('q')
    history.replaceState(null,'',url)
  }
  if(target)target.scrollIntoView({behavior:'instant'})
}
get('empty').querySelector('button').onclick=clear
clearButton.onclick=clear
query.addEventListener('input',()=>filter(true))
query.addEventListener('keydown',event=>{
  if(event.key==='Enter'){
    const match=document.querySelector('article:not([hidden]) h3 a')
    if(match){match.focus({preventScroll:true});match.click()}
  }
})
menu.addEventListener('click',event=>{
  if(compact.matches&&event.target.closest('a'))menu.open=false
})
document.addEventListener('click',event=>{
  if(compact.matches&&!menu.contains(event.target))menu.open=false
})
window.addEventListener('keydown',event=>{
  if(get('viewer').open||event.ctrlKey||event.metaKey||event.altKey)return
  if(event.key==='Escape'&&compact.matches)menu.open=false
  if(event.key==='/'&&document.activeElement!==query){
    event.preventDefault()
    query.focus()
    query.select()
  }
})
compact.addEventListener('change',setLayout)
window.addEventListener('scroll',updateMenu,{passive:true})
window.addEventListener('resize',updateMenu)
window.addEventListener('popstate',restore)
document.querySelector('search').hidden=false
setLayout()
restore()

const photos=[...document.querySelectorAll('a.shot')]
const viewer=get('viewer')
let current=0
function display(index){
  current=(index+photos.length)%photos.length
  const photo=photos[current]
  const title=photo.querySelector('img').alt
  get('large').src=photo.href
  get('large').alt=title
  get('label').textContent=(current+1)+' / '+photos.length+' · '+photo.closest('article, section').querySelector('h2,h3').textContent
}
for(const [index,photo] of photos.entries()){
  photo.insertAdjacentHTML('beforeend','<svg aria-hidden="true"><use href="#expand"/></svg>')
  photo.addEventListener('click',event=>{
    if(event.ctrlKey||event.metaKey||event.shiftKey||!viewer.showModal)return
    event.preventDefault()
    display(index)
    viewer.showModal()
  })
}
viewer.querySelector('.prev').onclick=()=>display(current-1)
viewer.querySelector('.next').onclick=()=>display(current+1)
viewer.querySelector('.exit').onclick=()=>viewer.close()
viewer.addEventListener('click',event=>{if(event.target===viewer)viewer.close()})
viewer.addEventListener('keydown',event=>{
  if(event.key==='ArrowRight')display(current+1)
  if(event.key==='ArrowLeft')display(current-1)
})
