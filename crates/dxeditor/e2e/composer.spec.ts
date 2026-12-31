import { test, expect } from '@playwright/test';
import { open, editor, caret, state, paste } from './helpers.js';

test('composer typing, chips and submit/background keys', async ({page}) => {
  await open(page,'/composer'); await caret(page); await page.keyboard.type('message');
  await page.getByRole('button',{name:'Insert chip',exact:true}).click();
  await expect(editor(page).locator('[data-composer-chip]')).toContainText('Ada');
  await caret(page); await page.keyboard.press('Shift+Enter'); await page.keyboard.type('line');
  await page.keyboard.press('ControlOrMeta+Alt+Enter');
  await expect.poll(async () => (await state(page)).events.join(' ')).toContain('BackgroundSubmit');
  await page.keyboard.press('ControlOrMeta+Enter');
  await expect.poll(async () => (await state(page)).events.join(' ')).toContain('Submit');
});

test('composer suggestion acceptance inserts a chip and Escape remembers dismissal', async ({page}) => {
  await open(page,'/composer'); await caret(page); await page.keyboard.type('/Attach');
  await expect(page.getByRole('listbox')).toBeVisible(); await expect(editor(page)).toBeFocused();
  await expect(page.getByRole('option').filter({hasText:'Attach Ada'})).toBeVisible();
  await page.keyboard.press('Enter'); await expect(editor(page).locator('[data-composer-chip]')).toContainText('Ada');
  await page.keyboard.type(' /Help'); await expect(page.getByRole('listbox')).toBeVisible();
  await page.keyboard.press('Escape'); await expect(page.getByRole('listbox')).toHaveCount(0);
});

test('composer suggestions open at their trigger, also after writing without them', async ({page}) => {
  await open(page,'/composer'); await caret(page);
  const list = page.getByRole('listbox');
  // Where the last `/` of the text stands.
  const trigger = () => editor(page).evaluate(root => {
    const nodes = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    const range = document.createRange();
    for (let node = nodes.nextNode(); node; node = nodes.nextNode()) {
      const at = node.textContent!.lastIndexOf('/');
      if (at >= 0) { range.setStart(node, at); range.setEnd(node, at + 1); }
    }
    return range.getBoundingClientRect().x;
  });
  for (const written of ['/', ' and some more words before the next one /']) {
    await page.keyboard.type(written);
    await expect.poll(async () => Math.abs((await list.boundingBox())!.x - await trigger())).toBeLessThan(12);
    await page.keyboard.press('Escape'); await expect(list).toHaveCount(0);
  }
});

test('composer Backspace selects then removes chips, structured paste restores them', async ({page}) => {
  await open(page,'/composer'); await page.getByRole('button',{name:'Insert chip',exact:true}).click();
  await caret(page); await page.keyboard.press('Backspace');
  await expect(editor(page).locator('[data-composer-chip]')).toHaveCount(1);
  await page.keyboard.press('Backspace'); await expect(editor(page).locator('[data-composer-chip]')).toHaveCount(0);
  await paste(page,{'application/x-semantic-composer+json':JSON.stringify({segments:[{Chip:{kind:'entity',label:'Ada',payload:{id:'entity-1'}}}],attachments:[]}), 'text/plain':'Ada'});
  await expect(editor(page).locator('[data-composer-chip]')).toHaveCount(1);
});
