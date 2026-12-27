'use strict'
function system(nav){
  // Client Hints can identify the OS while navigator.platform still carries
  // the architecture. Keep both, especially for Linux on ARM and tablets.
  const ua=nav.userAgent||''
  const os=[nav.userAgentData?.platform,nav.platform,ua].join(' ')
  if(nav.userAgentData?.mobile||/Android|iPhone|iPad|iPod|\biOS\b|CrOS|Chrome OS|Windows Phone/i.test(os))return ''
  if(/MacIntel|Macintosh|Mac OS|macOS|MacPPC/i.test(os))return nav.maxTouchPoints>1||/MacPPC/i.test(os)?'':'macos'
  if(/Windows NT|Win32|Win64|Windows/i.test(os)){
    if(/Windows NT [5-6]\.|Windows NT [0-9.]+; (?:ARM|Win32|x86[;)])/i.test(ua))return ''
    return 'windows'
  }
  if(/Linux/i.test(os)&&!/\b(?:arm|aarch|i[3-6]86|ppc|riscv|mips|s390)/i.test(os))return 'linux'
  return ''
}

// Use the same server-rendered links in the gallery and the catalog. Without
// reliable desktop platform information the manual list remains the destination.
{
  const os=system(navigator)
  const control=document.getElementById('primary')
  const row=os&&document.querySelector('article[data-os="'+os+'"]')
  const alternate=document.getElementById('alternatives')
  const href=row?row.querySelector('a').href:control.dataset[os]
  if(os&&href){
    const label={linux:'Linux',windows:'Windows',macos:'macOS'}[os]
    control.href=href
    control.setAttribute('download','')
    control.querySelector('span').textContent='Скачать для '+label
    if(row){
      row.classList.add('current')
      document.getElementById('primary-icon').setAttribute('href','#os-'+os)
      document.getElementById('detail').textContent=row.querySelector('small').textContent
    }
    alternate.hidden=false
  }else alternate.hidden=true
}
