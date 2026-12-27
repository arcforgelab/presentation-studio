'use strict'
const byId=id=>document.getElementById(id)
const modes=[...document.querySelectorAll('[data-view]')]
const views={
  show:['Вся программа в одном плейлисте','Соберите заставку, доклады и видеоролики в порядке выступлений. Выбранный слайд появится на экране зала, а на пульте останется видна вся программа.','Пульт форума «Север» с презентациями, видеозаставками и таймерами'],
  timers:['Ведущий видит, сколько времени осталось','Добавьте обратный отсчёт до следующего выступления и покажите его на сцене. При необходимости измените время прямо во время показа.','Управление таймерами на пульте'],
  screens:['Настройте проектор и монитор сцены','Назначьте выход каждому экрану, проверьте разрешение и выведите тестовую таблицу перед репетицией.','Настройки экранов и назначение выходов'],
  stage:['Подсказки для ведущего','На экране сцены можно разместить текущий и следующий слайды, таймер и сообщение для выступающего. Зрители видят только то, что предназначено залу.','Редактор экрана сцены с подсказками и таймером'],
  edit:[byId('view-title').textContent,byId('view-copy').textContent,byId('preview').alt],
  song:['Разделите песню на куплеты и припевы','Проверьте, как строки помещаются на экране, прямо в редакторе разбивки. Задайте порядок групп, чтобы повторять припев без копирования слайдов.','Редактор разбивки с текстом песни и миниатюрами слайдов'],
  automation:['Объявления сменяются сами','Задайте каждому слайду пять секунд и включите повтор. Пока идёт подготовка, Studio будет по кругу показывать объявления. Остановите таймлайн, когда ведущий выйдет на сцену.','Таймлайн из четырёх объявлений с включённым повтором и окном предпросмотра'],
  capture:['Запишите показ или выйдите в эфир','Выберите экран, разрешение и звук. Передавайте изображение по RTMP и, если нужна копия выступления, сохраните её на диске.','Настройки захвата экрана и записи в H.264']
}
const viewer = byId('viewer')
const magnify = byId('magnify')
let activeGallery

function fitImage(){
  magnify.setAttribute('aria-pressed','false')
  magnify.setAttribute('aria-label','Открыть в исходном размере')
  byId('image-area').scrollTo(0,0)
}

function swipe(element, change){
  let start
  element.addEventListener('pointerdown',event=>{
    start = event.isPrimary && event.pointerType==='touch' ? event : null
  })
  element.addEventListener('pointercancel',()=>{start=null})
  element.addEventListener('pointerup',event=>{
    if(!start || start.pointerId!==event.pointerId)return
    const dx=event.clientX-start.clientX, dy=event.clientY-start.clientY
    start=null
    if(Math.abs(dx)<42 || Math.abs(dx)<1.6*Math.abs(dy))return
    if(!change(dx<0?1:-1))return
    // A completed swipe can still generate a click on the zoom control.
    const suppress=click=>{click.preventDefault();click.stopImmediatePropagation()}
    element.addEventListener('click',suppress,{once:true,capture:true})
    setTimeout(()=>element.removeEventListener('click',suppress,true),400)
  })
}

// The two galleries share the fullscreen viewer, but keep independent selections.
function gallery(buttons, preview, open, items, selectItem){
  let selected=0, requested=0, ticket=0
  function updateViewer(){
    fitImage()
    byId('large').src=preview.getAttribute('src')
    byId('large').alt=preview.alt
    byId('label').textContent=(selected+1)+' / '+items.length+'  ·  '+buttons[selected].textContent.trim()
  }
  async function select(index){
    requested=(index+items.length)%items.length
    const i=requested, current=++ticket, item=items[i]
    const image=new Image()
    image.src=item.url
    try{await image.decode()}catch{
      if(!image.naturalWidth){
        if(ticket===current)requested=selected
        return
      }
    }
    if(ticket!==current)return
    selected=i
    preview.src=item.url
    preview.alt=item.alt
    selectItem(buttons[i],item)
    if(viewer.open && activeGallery===api)updateViewer()
  }
  const api={step:delta=>select(requested+delta)}
  buttons.forEach((button,i)=>{
    button.addEventListener('click',event=>{
      if(event.ctrlKey||event.metaKey||event.shiftKey||event.altKey)return
      event.preventDefault()
      select(i)
    })
    button.addEventListener('keydown',event=>{
      const to={ArrowLeft:i-1,ArrowRight:i+1,Home:0,End:buttons.length-1}[event.key]
      if(to===undefined)return
      event.preventDefault()
      buttons[(to+buttons.length)%buttons.length].focus({preventScroll:true})
      select(to)
    })
  })
  open.addEventListener('click',event=>{
    if(event.ctrlKey||event.metaKey||event.shiftKey||event.altKey)return
    event.preventDefault()
    activeGallery=api
    updateViewer()
    viewer.showModal()
  })
  return api
}

const outputs=[...document.querySelectorAll('[data-output]')]
const photo=byId('forum-screen'), expand=byId('forum-open')
const forum=gallery(outputs,photo,expand,outputs.map(button=>({
  url:button.getAttribute('href'),
  alt:button.querySelector('img').alt||photo.alt,
})),(button,item)=>{
  for(const option of outputs)option.removeAttribute('aria-current')
  button.setAttribute('aria-current','true')
  expand.href=item.url
  expand.setAttribute('aria-label',button.dataset.label)
  byId('forum-note').textContent=button.dataset.caption
})
swipe(expand,delta=>{forum.step(delta);return true})

const features=gallery(modes,byId('preview'),byId('enlarge'),modes.map(button=>{
  const [title,summary,alt]=views[button.dataset.view]
  return {title,summary,alt,url:'/assets/'+button.dataset.view+'.webp'}
}),(mode,item)=>{
  for(const tab of modes)tab.setAttribute('aria-pressed',String(tab===mode))
  byId('view-title').textContent=item.title
  byId('view-copy').textContent=item.summary
  byId('view-more').href='/features/#'+mode.dataset.topic
})
for(const [selector,delta] of [['.prev',-1],['.next',1]]){
  document.querySelector('.showcase '+selector).onclick=()=>features.step(delta)
  viewer.querySelector(selector).onclick=()=>activeGallery.step(delta)
}
viewer.querySelector('.exit').onclick=()=>viewer.close()
viewer.addEventListener('click',event=>{if(event.target===viewer)viewer.close()})
viewer.addEventListener('keydown',event=>{
  if(event.key==='ArrowRight'||event.key==='ArrowLeft'){
    event.preventDefault()
    activeGallery.step(event.key==='ArrowRight'?1:-1)
  }
})
magnify.addEventListener('click',event=>{
  if(magnify.getAttribute('aria-pressed')==='true')return fitImage()
  const area=byId('image-area'), image=byId('large')
  const rect=area.getBoundingClientRect()
  const fit=Math.min(rect.width/image.naturalWidth,rect.height/image.naturalHeight)
  const x=event.detail?(event.clientX-rect.left-rect.width/2)/fit:0
  const y=event.detail?(event.clientY-rect.top-rect.height/2)/fit:0
  magnify.setAttribute('aria-pressed','true')
  magnify.setAttribute('aria-label','Вписать в окно')
  area.scrollTo((area.scrollWidth-rect.width)/2+x,(area.scrollHeight-rect.height)/2+y)
})
swipe(magnify,delta=>{
  if(magnify.getAttribute('aria-pressed')==='true')return false
  activeGallery.step(delta)
  return true
})
