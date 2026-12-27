const get = id => document.getElementById(id)
const part=location.hash.slice(1)
const device=part==='device'
const ticket=/^ticket=[a-f0-9]{64}$/.test(part)?part.slice(7):null
if(ticket)history.replaceState(null,'',location.pathname)
async function api(path,body){
  const r=await fetch('/api/v1/auth/'+path,{method:body?'POST':'GET',redirect:'error',credentials:'same-origin',
    headers:{'X-Ekkya-Studio':'1','Content-Type':'application/json'},body:body?JSON.stringify(body):undefined})
  if(r.status===401&&path==='session')return {}
  const data=await r.json()
  if(!r.ok)throw Error(data.error||'Не удалось установить соединение.')
  return data
}
function display(user){
  get('start').hidden=!!user
  get('signed').hidden=!user
  if(user){
    get('heading').textContent='Вы вошли в Studio'
    get('copy').textContent='Вход на сайте и на компьютере подтверждается отдельно.'
    get('name').textContent=user.name
    get('org').textContent=user.organization
    get('type').textContent=(user.kind==='member'?'Личный кабинет':'Команда')+' · '+user.host
    const home='https://'+user.host
    get('space').href=home+(user.kind==='member'?'/me':'/team')
    get('manage').href=home+'/api/v1/studio/connect'+(user.kind==='member'?'#member':'')
  }else if(device){
    get('heading').textContent='Подключить компьютер'
    get('copy').textContent='Укажите пространство Ekkya. На следующем шаге введите код из Studio на вашем компьютере.'
  }
}
const report=err=>{get('error').textContent=err.message||'Не удалось установить соединение.'}
get('start').onsubmit=async event=>{
  event.preventDefault()
  get('error').textContent=''
  const action=event.target.querySelector('button')
  action.disabled=true
  try{
    const workspace=get('slug').value.trim().toLowerCase().replace(/^https?:\/\//,'').split('/')[0].replace(/\.ekkya\.ru$/,'')
    const {url}=await api('web/start',{workspace,mode:device?'device':'web'})
    const next=new URL(url)
    if(next.protocol!=='https:'||!next.hostname.endsWith('.ekkya.ru')||next.pathname!=='/api/v1/studio/connect')throw Error('Проверьте адрес пространства.')
    location.assign(next.href)
  }catch(e){report(e);action.disabled=false}
}
get('logout').onclick=async()=>{
  try{await api('logout',{});location.replace('/')}catch(e){report(e)}
}
async function init(){
  if(device){display(null);return}
  try{const {user}=ticket?await api('web/finish',{ticket}):await api('session');display(user)}
  catch(e){display(null);report(e)}
}
init()
