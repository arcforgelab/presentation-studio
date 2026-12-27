'use strict'
for (const button of document.querySelectorAll('.hash button')) {
  const code = button.previousElementSibling
  button.hidden = false
  button.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(code.textContent)
      button.textContent = 'Скопировано'
    } catch {
      window.getSelection().selectAllChildren(code)
      button.textContent = 'Выделено'
    }
    setTimeout(() => {button.textContent = 'Копировать'}, 2000)
  })
}
