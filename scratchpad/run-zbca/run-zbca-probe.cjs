const { chromium } = require(process.cwd() + '/node_modules/@playwright/test');
(async () => {
 const browser = await chromium.launch({headless:true});
 const page = await browser.newPage({viewport:{width:900,height:700}});
 const errors=[]; page.on('pageerror', e=>errors.push(e.message));
 await page.route('**/*', route => { const u=new URL(route.request().url()); return u.hostname==='127.0.0.1' ? route.continue() : route.abort(); });
 await page.goto('http://127.0.0.1:45871/',{waitUntil:'networkidle'});
 console.log('base', JSON.stringify({h1:await page.locator('h1').innerText(), buttonStyle:await page.evaluate(()=>getComputedStyle(document.querySelector('button')).borderStyle), sheets:await page.locator('link[rel=stylesheet]').count()}));
 await page.goto('http://127.0.0.1:45871/?ai=1',{waitUntil:'networkidle'});
 console.log('ai', JSON.stringify({body:(await page.locator('body').innerText()).slice(0,250),textareas:await page.locator('textarea').count(),buttons:await page.locator('button').count(),errors}));
 if(await page.locator('textarea').count()) {
  await page.evaluate(async ()=> { for(let i=0;i<100;i++) { window.spikeAppend('stream-'+String(i).padStart(3,'0')+' x'.repeat(100)); await Promise.resolve(); } });
  console.log('stream',JSON.stringify({first:await page.locator('[data-testid=chat]').innerText().then(x=>x.includes('stream-000')),last:await page.locator('[data-testid=chat]').innerText().then(x=>x.includes('stream-099')),chars:(await page.locator('[data-testid=chat]').innerText()).length}));
  const input=page.locator('textarea'); await input.fill('hello'); await input.press('Shift+Enter'); console.log('shift',JSON.stringify({count:await page.locator('[data-testid=count]').innerText(),value:await input.inputValue()}));
  await input.press('Enter'); console.log('enter',JSON.stringify({count:await page.locator('[data-testid=count]').innerText()}));
  await input.evaluate(el=> { el.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true,data:'あ'})); el.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',code:'Enter',keyCode:13,which:13,isComposing:true,bubbles:true,cancelable:true})); el.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true,data:'あ'})); });
  console.log('ime-synthetic',JSON.stringify({count:await page.locator('[data-testid=count]').innerText(),value:await input.inputValue()}));
  await page.locator('button').last().click(); console.log('button-submit',JSON.stringify({count:await page.locator('[data-testid=count]').innerText()}));
  console.log('css',JSON.stringify(await page.evaluate(()=>({sheets:[...document.styleSheets].map(s=>s.href),bodyMargin:getComputedStyle(document.body).margin,buttonBorder:getComputedStyle(document.querySelector('button')).borderStyle}))));
 }
 console.log('errors',JSON.stringify(errors)); await browser.close();
})().catch(e=>{console.error(e); process.exitCode=1});
