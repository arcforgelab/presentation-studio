'use strict'
const byId=id=>document.getElementById(id)
const modes=[...document.querySelectorAll('[data-view]')]
const views={
  show:[byId('view-title').textContent,byId('view-copy').textContent,byId('preview').alt],
  bible:['Найдите стих, пока звучит проповедь','Выберите книгу, главу и стих или введите ссылку. Читайте контекст слева. Зал увидит подготовленный текст только после нажатия «Показать».','Выбор места Писания в сетке из 66 книг'],
  style:['Оформите стих и ссылку отдельно','Перетащите блоки, настройте шрифт и выделите нужные слова. Сохраните стиль для следующих чтений или примените его к одному отрывку.','Оформление текста стиха и библейской ссылки'],
  stage:['Подсказки для ведущего','На экране сцены можно разместить текущий и следующий слайды, таймер и сообщение для выступающего. Зрители видят только то, что предназначено залу.','Редактор экрана сцены с подсказками и таймером'],
  edit:['Соберите слайд из отдельных объектов','Перемещайте текст, меняйте размеры блоков и выравнивайте несколько объектов за один раз. Готовое оформление можно применить ко всей презентации.','Слайд объявления в редакторе с выбранным заголовком и настройками текста'],
  song:['Разделите песню на куплеты и припевы','Проверьте, как строки помещаются на экране, прямо в редакторе разбивки. Задайте порядок групп, чтобы повторять припев без копирования слайдов.','Редактор разбивки с текстом песни и миниатюрами слайдов'],
  automation:['Объявления сменяются сами','Задайте каждому слайду пять секунд и включите повтор. Пока идёт подготовка, Studio будет по кругу показывать объявления. Остановите таймлайн, когда ведущий выйдет на сцену.','Таймлайн из четырёх объявлений с включённым повтором и окном предпросмотра'],
  capture:['Запишите показ или выйдите в эфир','Выберите экран, разрешение и звук. Передавайте изображение по RTMP и, если нужна копия выступления, сохраните её на диске.','Настройки захвата экрана и записи в H.264']
}
const viewer=byId('viewer')
let current=0,revision=0
async function select(index){
  current=(index+modes.length)%modes.length
  const ticket=++revision
  const mode=modes[current],id=mode.dataset.view
  const source='/assets/'+id+'.webp'
  const image=new Image()
  image.src=source
  try{await image.decode()}catch{if(!image.naturalWidth)return}
  if(ticket!==revision)return
  for(const tab of modes)tab.setAttribute('aria-pressed',String(tab===mode))
  const [title,summary,alt]=views[id]
  byId('view-title').textContent=title
  byId('view-copy').textContent=summary
  byId('view-more').href='/features/#'+mode.dataset.topic
  for(const target of [byId('preview'),byId('large')]){target.src=source;target.alt=alt}
  byId('label').textContent=(current+1)+' / '+modes.length+'  ·  '+mode.textContent
}
modes.forEach((tab,i)=>tab.addEventListener('click',()=>select(i)))
document.querySelectorAll('.next').forEach(b=>b.onclick=()=>select(current+1))
document.querySelectorAll('.prev').forEach(b=>b.onclick=()=>select(current-1))
byId('enlarge').onclick=()=>{
  byId('large').src=byId('preview').src
  byId('large').alt=byId('preview').alt
  byId('label').textContent=(current+1)+' / '+modes.length+'  ·  '+modes[current].textContent
  viewer.showModal()
}
viewer.querySelector('.exit').onclick=()=>viewer.close()
viewer.addEventListener('click',e=>{if(e.target===viewer)viewer.close()})
viewer.addEventListener('keydown',e=>{
  if(e.key==='ArrowRight')select(current+1)
  if(e.key==='ArrowLeft')select(current-1)
})

// An illustrative handoff between two displays. No connection to a live desk.
const cues = [
  ['Добро пожаловать','Воскресное служение','05:00','Пригласить всех в зал','Чтение'],
  ['Всему своё время','Екклесиаст 3:1','12:00','Прочитать стихи 1–8','Объявления'],
  ['Встреча команды','Среда · 19:00','02:00','Напомнить о встрече','Завершение'],
]
const switches = [...document.querySelectorAll('[data-slide]')]
switches.forEach((button, i) => button.addEventListener('click', () => {
  for (const option of switches) option.setAttribute('aria-pressed',String(option===button))
  document.querySelector('.hall').dataset.background = button.dataset.slide
  const fields = ['audience','caption','time','cue','after']
  fields.forEach((id, j) => { byId(id).textContent = cues[i][j] })
}))
document.querySelector('.cues').hidden = false
