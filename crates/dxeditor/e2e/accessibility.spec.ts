import { test, expect } from '@playwright/test';
import { open, editor, caret, selectText, state } from './helpers.js';

test('formatting, image and table toolbars support roving keyboard focus', async ({page}) => {
  for (const kind of ['text', 'image', 'table']) {
    await open(page, kind === 'text' ? '/blocks' : `/blocks?fixture=${kind}`);
    if (kind === 'text') {
      await caret(page);
      await page.keyboard.type('Format me');
      await selectText(editor(page).locator('[data-content-kind=paragraph]'));
    } else if (kind === 'image') {
      await editor(page).locator('img').click();
    } else {
      await caret(page, editor(page).locator('td,th').first());
    }
    const toolbar = page.getByRole('toolbar', {name: kind === 'text' ? 'Text formatting' : kind === 'image' ? 'Image controls' : 'Table editing', exact: true});
    await expect(toolbar).toBeVisible();
    await expect(toolbar.locator('[tabindex="0"]:visible')).toHaveCount(1);
    const buttons = toolbar.getByRole('button');
    await buttons.first().focus();
    await expect(buttons.first()).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await expect(buttons.nth(1)).toBeFocused();
    await expect(toolbar.locator('[tabindex="0"]:visible')).toHaveCount(1);
    await page.keyboard.press('ArrowLeft');
    await expect(buttons.first()).toBeFocused();
    await expect(toolbar.locator('[tabindex="0"]:visible')).toHaveCount(1);
  }
});

test('Escape and then Tab leaves the editor in either direction', async ({page}) => {
  await open(page);
  const inside = () => page.evaluate(() => !!document.activeElement?.closest('.dxeditor'));
  await expect(editor(page)).toHaveAccessibleDescription(/Escape.*Tab/);

  // Without Escape, or with another key in between, Tab belongs to the document.
  await caret(page);
  for (const keys of [['Tab'], ['Escape', 'Enter', 'Tab']]) {
    for (const key of keys) await page.keyboard.press(key);
    await expect(editor(page)).toBeFocused();
  }
  // So it does after an Escape that closed a menu.
  await page.keyboard.press('Enter');
  await page.keyboard.type('/');
  await expect(page.getByRole('listbox')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('listbox')).toHaveCount(0);
  await page.keyboard.press('Tab');
  await expect(editor(page)).toBeFocused();

  const before = (await state(page)).document;
  await page.keyboard.press('Escape');
  await page.keyboard.press('Shift+Tab');
  await expect(page.getByRole('button', {name: 'Snapshot'})).toBeFocused();

  // Tabbing back in and out again passes the editor.
  await page.evaluate(() => {
    const after = document.createElement('button');
    after.textContent = 'After the editor';
    document.body.append(after);
  });
  await page.keyboard.press('Tab');
  await expect(editor(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', {name: 'After the editor'})).toBeFocused();
  expect(await inside()).toBe(false);
  expect((await state(page)).document).toEqual(before);
});

test('Tab stays in the editor when a menu was used after Escape', async ({page}) => {
  await open(page);
  const paragraph = editor(page).locator('[data-content-kind=paragraph]').first();
  await caret(page, paragraph);

  await page.keyboard.press('Escape');
  await paragraph.hover();
  await page.getByRole('button', {name: 'Insert block', exact: true}).click();
  await page.getByRole('option', {name: /Bulleted list/}).click();
  await page.keyboard.press('Tab');
  await expect(editor(page)).toBeFocused();

  await page.keyboard.press('Escape');
  await paragraph.hover();
  await page.getByRole('button', {name: 'Block actions', exact: true}).click();
  await expect(page.getByRole('menu', {name: 'Block actions'})).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu', {name: 'Block actions'})).toHaveCount(0);
  await page.keyboard.press('Tab');
  await expect(editor(page)).toBeFocused();
});

test('who comes back after Escape and Tab writes on without replacing a block', async ({page}) => {
  const leaveAndWrite = async (escapes: number) => {
    for (let press = 0; press < escapes; press++) await page.keyboard.press('Escape');
    await page.keyboard.press('Shift+Tab');
    await expect(editor(page)).not.toBeFocused();
    await page.keyboard.press('Tab');
    await expect(editor(page)).toBeFocused();
    await page.keyboard.type('Z');
  };
  await open(page);
  const paragraph = editor(page).locator('[data-content-kind=paragraph]').first();
  await caret(page, paragraph);
  await page.keyboard.type('Kept text');
  for (const escapes of [1, 2]) await leaveAndWrite(escapes);
  await expect(editor(page)).toContainText('Kept text');
  await expect.poll(async () => JSON.stringify((await state(page)).document).split('Z').length).toBe(3);

  // An island that Escape selects as a whole stays, too.
  await open(page, '/islands');
  const island = editor(page).getByTestId('island').first();
  await island.getByRole('textbox', {name: 'Island input'}).click();
  await leaveAndWrite(1);
  await expect(island).toBeVisible();
  await expect.poll(async () => JSON.stringify((await state(page)).document)).toContain('Z');
});
