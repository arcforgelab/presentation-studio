#!/usr/bin/env node
/** Check the public Studio pages, or pass a prepared release's "current" directory.
 * Uses an empty Playwright context. Does not submit credentials or start downloads.
 * Requires playwright-core, with Chromium or WebKit installed. CLI environment
 * variables BROWSER_ENGINE and BROWSER_BIN select an existing test browser.
 */
'use strict'
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const playwright = require('playwright-core')
const root = process.argv[2] && fs.realpathSync(process.argv[2])
const origin = 'https://studio.ekkya.ru'
const engine = process.env.BROWSER_ENGINE || 'chromium'
const cases = [
  [1440,'Windows NT 10.0; Win64; x64','Win32','Windows-x64.exe'],
  [1280,'Macintosh; Intel Mac OS X 10_15_7','MacIntel','macOS-Universal.dmg'],
  [1024,'X11; Linux x86_64','Linux x86_64','Linux-x86_64.run'],
  [901,'X11; Linux x86_64','Linux aarch64',null,0,'Linux'],
  [890,'X11; Linux aarch64','Linux aarch64',null],
  [768,'Macintosh; Intel Mac OS X 10_15','MacIntel',null,5],
  [560,'X11; CrOS x86_64','Linux x86_64',null],
  [390,'iPhone; CPU iPhone OS 18_0 like Mac OS X','iPhone',null,5],
  [320,'Linux; Android 15','Linux armv8l',null,5,'Android'],
  [373,'Unknown','',null],
  [1180,'Windows NT 6.1; Win64; x64','Win32',null],
  [1140,'X11; Linux i686','Linux i686',null],
  [1330,'Windows NT 10.0; ARM64','Win32',null],
]
const failures = []
async function inspect(browser, [width,ua,platform,suffix,touch=0,hint]) {
  const context = await browser.newContext({
    viewport:{width,height:940}, userAgent:'Mozilla/5.0 ('+ua+')',
    hasTouch:touch>0, acceptDownloads:false, reducedMotion:'reduce',
  })
  try {
    await context.addInitScript(({platform,touch,hint})=>{
      Object.defineProperties(navigator, {
        platform:{value:platform}, maxTouchPoints:{value:touch},
        userAgentData:{value:hint?{platform:hint,mobile:hint==='Android'}:undefined},
      })
    }, {platform,touch,hint})
    if (root) await context.route('**/*',async route=>{
      const url = new URL(route.request().url())
      assert.equal(url.origin,origin)
      if (url.pathname==='/api/v1/auth/session') return route.fulfill({json:{user:null}})
      const file = path.resolve(root,'.'+url.pathname+(url.pathname.endsWith('/')?'index.html':''))
      assert.ok(fs.realpathSync(file).startsWith(root+path.sep))
      await route.fulfill({path:file})
    })
    const page = await context.newPage()
    page.on('pageerror',err=>failures.push(err.message))
    page.on('response',r=>{if(r.status()>=400)failures.push(r.status()+' '+r.url())})
    page.setDefaultTimeout(15000)
    async function open(pagePath) {
      const response = await page.goto(origin+pagePath,{waitUntil:'networkidle',timeout:45000})
      assert.equal(response.status(),200)
      const primary = page.locator('#primary')
      const href = await primary.getAttribute('href')
      assert.ok(href.endsWith(suffix || '#download'),[width,platform,href].join(' '))
      assert.equal(await primary.getAttribute('download')!==null,Boolean(suffix))
      assert.equal(await page.locator('#alternatives').isVisible(),Boolean(suffix))
      assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth),width)
      const overflows = await page.evaluate(()=>[...document.querySelectorAll('.top,.modes,article,.topics,.tools,aside,.finder,section,footer')].filter(
        el=>el.scrollWidth>el.clientWidth+4).map(el=>el.id||el.className||el.tagName))
      assert.deepEqual(overflows,[])
    }
    await open('/')
    assert.equal(await page.locator('#download article[data-os] a[download]').count(),3)
    assert.equal(await page.locator('#migrator article a[download]').count(),2)
    assert.equal(await page.locator('#migrator a[download]').count(),4)
    assert.equal(await page.locator('.top a[href="https://ekkya.ru/"]').isVisible(),true)
    assert.equal(await page.locator('.top a[href="/releases/"]').isVisible(),true)
    assert.doesNotMatch(await page.locator('body').innerText(),/церк(ов|в)/iu)
    if (width===1440 || width===390 || width===320) {
      const forum = page.locator('#forum-screen')
      const controls = page.locator('[data-output]')
      assert.equal(await controls.count(),3)
      const firstHeight = await page.locator('.opening').evaluate(el=>el.offsetHeight)
      const captions = new Set()
      for (const name of ['operator','audience','stage']) {
        const btn = page.locator('[data-output="'+name+'"]')
        const href = '/assets/forum-'+name+'.webp'
        await btn.click()
        await page.waitForFunction(src=>document.getElementById('forum-screen').src.endsWith(src),href)
        await forum.evaluate(el=>el.decode())
        assert((await forum.evaluate(el=>el.naturalWidth)) >= 1600)
        assert.equal(await btn.getAttribute('aria-current'),'true')
        assert.equal(await page.locator('[data-output][aria-current]').count(),1)
        assert.equal(await page.locator('#forum-open').getAttribute('href'),href)
        assert.equal(await page.locator('.opening').evaluate(el=>el.offsetHeight),firstHeight)
        captions.add(await page.locator('#forum-note').innerText())
      }
      assert.equal(captions.size,3)
      await forum.click()
      await page.locator('dialog[open] #large[src$="forum-stage.webp"]').waitFor()
      await page.locator('#magnify').click()
      assert.equal(await page.locator('#magnify').getAttribute('aria-pressed'),'true')
      await page.keyboard.press('ArrowRight')
      await page.locator('#large[src$="forum-operator.webp"]').waitFor()
      assert.equal(await page.locator('#magnify').getAttribute('aria-pressed'),'false')
      await page.keyboard.press('Escape')
      await controls.first().press('ArrowLeft')
      await page.locator('[data-output="stage"][aria-current="true"]').waitFor()
      await controls.last().press('Home')
      await page.locator('[data-output="operator"][aria-current="true"]').waitFor()
      const latest=await page.locator('.edition').getAttribute('href')
      const archive=await context.newPage()
      await archive.goto(origin+'/releases/')
      const links=await archive.locator('.row').evaluateAll(rows=>rows.map(a=>a.pathname))
      assert(links.includes(latest))
      assert(links.length>=4)
      for(const path of links){
        const response=await archive.goto(origin+path)
        assert.equal(response.status(),200)
        assert.equal(await archive.evaluate(()=>document.documentElement.scrollWidth),width)
        const files=archive.locator('article')
        assert(await files.count()>=3)
        for(const file of await files.all()){
          assert.match(await file.locator('code').innerText(),/^[0-9a-f]{64}$/)
          assert((await file.locator('a[download]').getAttribute('href')).includes('/'+path.split('/')[2]+'/'))
        }
        await archive.locator('article button').first().click()
        await archive.getByText(/Скопировано|Выделено/).waitFor()
      }
      await archive.close()
    }
    const topics = await page.locator('.topics a').evaluateAll(items=>items.map(a=>a.hash))
    const modes = await page.locator('button[data-view]').evaluateAll(items=>items.map(i=>i.dataset))
    if (width===1440 || width===390) {
      for (const {view,topic} of modes) {
        await page.locator('button[data-view="'+view+'"]').click()
        await page.locator('#preview[src="/assets/'+view+'.webp"]').waitFor()
        assert.equal(await page.locator('#view-more').getAttribute('href'),'/features/#'+topic)
      }
      await page.locator('#enlarge').click()
      await page.locator('dialog[open]').waitFor()
      await page.keyboard.press('ArrowRight')
      await page.locator('#large[src="/assets/'+modes[0].view+'.webp"]').waitFor()
      await page.keyboard.press('Escape')
      assert.equal(await page.locator('dialog[open]').count(),0)
    }
    await open('/features/')
    const nav = page.locator('#sections nav a')
    assert.deepEqual(await nav.evaluateAll(items=>items.map(a=>a.hash)),topics)
    assert.equal(await page.locator('#entries section').count(),topics.length)
    for(const {topic} of modes) assert.equal(await page.locator('#'+topic).count(),1)
    if (width===1440 || width===390) {
      await page.evaluate(()=>Promise.all([...document.querySelectorAll('img[src]')].map(img=>{
        img.loading='eager'
        return img.decode()
      })))
      const input = page.locator('#query')
      const total = await page.locator('article').count()
      await input.fill('absent-feature-test-49383')
      await page.locator('#empty button').click()
      for(const [word,expected] of Object.entries({
        reflow:'reflow', 'Ctrl+R':'reflow', '.pptx':'powerpoint', '.rvbible':'bible-import',
        'миДи':'midi','ТАЙМЛАЙН':'timeline','стиха и ссылки':'verse-style',arrangements:'arrangements',RTMP:'rtmp',
      })) {
        await input.fill(word)
        await page.locator('#'+expected+':not([hidden])').waitFor()
        assert.equal(new URL(page.url()).searchParams.get('q'),word)
      }
      await page.reload({waitUntil:'networkidle'})
      assert.equal(await input.inputValue(),'RTMP')
      await page.locator('#clear').click()
      assert.equal(await page.locator('article:not([hidden])').count(),total)
      const summary=page.locator('#sections summary')
      if(await summary.isVisible())await summary.click()
      await page.locator('#sections a[href="#bible"]').click()
      await page.waitForFunction(()=>Math.abs(document.querySelector('#bible').getBoundingClientRect().top)<75)
      await page.locator('#bible .shot').first().click()
      await page.keyboard.press('ArrowRight')
      await page.locator('#large[src*="style.webp"]').waitFor()
      await page.keyboard.press('Escape')
      await page.goto(origin+'/features/#verse-style')
      await page.waitForFunction(()=>Math.abs(document.querySelector('#verse-style').getBoundingClientRect().top)<80)
      assert.equal(await page.locator('article:target').getAttribute('id'),'verse-style')
    }
    console.log(engine,width,platform||'unknown',suffix||'manual','OK')
  } finally {
    await context.close()
  }
}
async function run() {
  assert.ok(['chromium','webkit','firefox'].includes(engine))
  const browser=await playwright[engine].launch({executablePath:process.env.BROWSER_BIN || undefined})
  try {
    for(const row of cases) await inspect(browser,row)
    assert.deepEqual(failures,[])
  } finally {
    await browser.close()
  }
}
run().catch(err=>{console.error(err);process.exitCode=1})
