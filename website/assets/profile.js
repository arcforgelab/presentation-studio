'use strict'
window.addEventListener('pageshow',async()=>{
  try{
    const r=await fetch('/api/v1/auth/session?optional=1',{headers:{'X-Ekkya-Studio':'1'},credentials:'same-origin',cache:'no-store',redirect:'error'})
    const data=r.ok?await r.json():{}
    const account=document.getElementById('account')
    if(data.user?.name){
      account.querySelector('span').textContent=data.user.name
      account.setAttribute('aria-label','Мой профиль · '+data.user.name)
    }else if(!account.querySelector('.long-label')){
      account.querySelector('span').textContent='Войти'
      account.setAttribute('aria-label','Войти через Ekkya')
    }
  }catch{ /* The page and all downloads work without a session. */ }
})
