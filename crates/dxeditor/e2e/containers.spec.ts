import { test, expect, type Page } from '@playwright/test';
import { open, editor, caret, state, blocks, paste } from './helpers.js';

/** The document in short: `Before (60: Left one, Left two | 40: Right one) After`. */
function outline(list: any[]): string {
  return list.map(block => {
    const [content, children] = block.content;
    const inside = children?.content || [];
    const parts = () => inside.map((part: any) => {
      const { label, width } = part.content[0].attrs || {};
      return `${label ?? width ?? ''}: ${outline(part.content[1]?.content || [])}`;
    }).join(' | ');
    if (content.kind === 'flow_columns') return `(${parts()})`;
    if (content.kind === 'flow_tabs') return `[${parts()}]`;
    const text = (content.content || []).map((node: any) => node.text ?? '').join('') || (content.kind === 'paragraph' ? '_' : content.kind);
    return inside.length ? `${text} {${outline(inside)}}` : text;
  }).join(', ');
}
const doc = async (page: Page) => outline(blocks((await state(page)).document));
const text = (page: Page, value: string) => editor(page).locator('[data-inline-container]', { hasText: value }).first();
const block = (page: Page, value: string) => text(page, value).locator('xpath=ancestor::*[contains(@class,"dx-block")][@data-uid][1]');
const tab = (page: Page, name: string) => editor(page).getByRole('tab', { name, exact: true });
const grip = (page: Page) => page.getByRole('button', { name: 'Block actions', exact: true });
const indicator = (page: Page) => page.locator('.dx-block-drop-indicator');
const item = (page: Page, name: string | RegExp) => page.getByRole('menuitem', { name, exact: typeof name === 'string' });
const group = async (page: Page, name: string) => page.locator('summary', { hasText: new RegExp(`^${name}$`) }).click();
const box = async (page: Page, value: string) => (await block(page, value).boundingBox())!;

const COLUMNS = 'Before, (60: Left one, Left two | 40: Right one, Right two), After';
const TABS = 'Before, [Notes: Note one, Note two | Sources: Source one], After';

async function openMenu(page: Page, value: string) {
  await text(page, value).hover();
  await grip(page).click();
  await expect(page.getByRole('menu', { name: 'Block actions' })).toBeVisible();
}
async function drag(page: Page, value: string, x: number, y: number) {
  await text(page, value).hover();
  await expect(grip(page)).toHaveAttribute('data-dxeditor-drag', (await block(page, value).getAttribute('data-uid'))!);
  const from = (await grip(page).boundingBox())!;
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(from.x + from.width / 2 + 10, from.y + from.height / 2, { steps: 4 });
  await page.mouse.move(x, y, { steps: 10 });
  await page.mouse.move(x + 1, y);
}
/** Undo restores the document in one step, redo brings the change back. */
async function oneStep(page: Page, before: string) {
  const after = await doc(page);
  expect(after).not.toBe(before);
  await page.keyboard.press('ControlOrMeta+z');
  await expect.poll(() => doc(page)).toBe(before);
  await page.keyboard.press('ControlOrMeta+Shift+z');
  await expect.poll(() => doc(page)).toBe(after);
}

test('typing, splitting and joining stay within a column', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await caret(page, text(page, 'Left two'));
  await page.keyboard.type('!');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Left three');
  expect(await doc(page)).toBe('Before, (60: Left one, Left two!, Left three | 40: Right one, Right two), After');
  await caret(page, text(page, 'Right one'), false);
  await page.keyboard.press('Backspace');
  expect(await doc(page)).toBe('Before, (60: Left one, Left two!, Left three | 40: Right one, Right two), After');
  // The arrow keys cross every border in reading order.
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.type('?');
  expect(await doc(page)).toContain('Left three? |');
});

test('a pointer selection turns into one of blocks at a border and shrinks again', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  const from = (await text(page, 'Left one').boundingBox())!;
  const within = (await text(page, 'Left two').boundingBox())!;
  const across = (await text(page, 'After').boundingBox())!;
  await page.mouse.move(from.x + 4, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(across.x + 20, across.y + across.height / 2, { steps: 8 });
  await expect(block(page, 'Right one')).toHaveAttribute('data-selected', '');
  await expect(block(page, 'After')).toHaveAttribute('data-selected', '');
  await page.mouse.move(within.x + 30, within.y + within.height / 2, { steps: 8 });
  await expect(editor(page).locator('[data-selected]')).toHaveCount(0);
  await page.mouse.move(across.x + 20, across.y + across.height / 2, { steps: 8 });
  await page.mouse.up();
  await page.keyboard.press('Delete');
  expect(await doc(page)).toBe('Before, (60: _ | 40: _), _');
  await page.keyboard.press('ControlOrMeta+z');
  await expect.poll(() => doc(page)).toBe(COLUMNS);
});

test('a triple click at the end of a column selects only that line', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await text(page, 'Left two').click({ clickCount: 3 });
  await page.keyboard.type('New');
  expect(await doc(page)).toBe('Before, (60: Left one, New | 40: Right one, Right two), After');
  await text(page, 'Right two').click({ clickCount: 3 });
  await page.keyboard.type('Newer');
  expect(await doc(page)).toBe('Before, (60: Left one, New | 40: Right one, Newer), After');
});

test('select all grows from the block to the column to the document', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await text(page, 'Left one').click();
  const selected = editor(page).locator('[data-selected]');
  await page.keyboard.press('ControlOrMeta+a');
  await expect(selected).toHaveCount(0);
  await page.keyboard.press('ControlOrMeta+a');
  await expect(block(page, 'Left two')).toHaveAttribute('data-selected', '');
  await expect(block(page, 'Right one')).not.toHaveAttribute('data-selected', '');
  await page.keyboard.press('ControlOrMeta+a');
  await expect(block(page, 'After')).toHaveAttribute('data-selected', '');
});

test('blocks are dragged into, within and out of columns', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  const right = await box(page, 'Right one');
  await drag(page, 'Before', right.x + 24, right.y + 3);
  await expect(indicator(page)).toBeVisible();
  const line = (await indicator(page).boundingBox())!;
  expect(Math.abs(line.x - right.x)).toBeLessThan(2);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toBe('(60: Left one, Left two | 40: Before, Right one, Right two), After');
  await oneStep(page, COLUMNS);

  // Below the last block of the shorter column.
  const left = await box(page, 'Left two');
  await drag(page, 'Right two', left.x + 24, left.y + left.height + 6);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toBe('(60: Left one, Left two, Right two | 40: Before, Right one), After');

  const after = await box(page, 'After');
  await drag(page, 'Left one', after.x + 24, after.y + after.height - 2);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toBe('(60: Left two, Right two | 40: Before, Right one), After, Left one');
});

test('a block dropped at the side of another makes columns', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  const after = await box(page, 'After');
  await drag(page, 'Before', after.x + after.width - 6, after.y + after.height / 2);
  const line = (await indicator(page).boundingBox())!;
  expect(line.height).toBeGreaterThan(line.width);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toBe('(60: Left one, Left two | 40: Right one, Right two), (: After | : Before), _');
  await oneStep(page, COLUMNS);
  // Beside a column it makes a third one.
  const right = await box(page, 'Right two');
  await drag(page, 'Left one', right.x + right.width - 4, right.y + right.height / 2);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toContain('Right two | : Left one), (: After');
});

test('columns are resized with the pointer and the keyboard', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await text(page, 'Left one').click();
  const border = page.getByRole('separator', { name: 'Width of column 1' });
  const bounds = (await border.boundingBox())!;
  const before = await box(page, 'Left one');
  await page.mouse.move(bounds.x + 5, bounds.y + bounds.height / 2);
  await page.mouse.down();
  await page.mouse.move(bounds.x - 95, bounds.y + bounds.height / 2, { steps: 10 });
  const during = await box(page, 'Left one');
  expect(Math.abs(before.width - 100 - during.width)).toBeLessThan(3);
  expect(await doc(page)).toBe(COLUMNS);
  await page.mouse.up();
  expect(Math.abs((await box(page, 'Left one')).width - during.width)).toBeLessThan(2);
  await oneStep(page, COLUMNS);
  await page.keyboard.press('ControlOrMeta+z');
  await border.focus();
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => doc(page)).toContain('(65: Left one, Left two | 35: ');
  await expect(border).toHaveAttribute('aria-valuenow', '65');
  await expect(border).toBeFocused();
  await border.dblclick();
  await expect.poll(() => doc(page)).toContain('(50: Left one, Left two | 50: ');
});

test('the block menu adds, moves, removes and dissolves columns', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await openMenu(page, 'Left one');
  await group(page, 'Column');
  await item(page, 'Add column').click();
  await page.keyboard.type('Middle');
  await expect.poll(() => doc(page)).toContain('Left two | : Middle | 40: Right one');
  await openMenu(page, 'Middle');
  await group(page, 'Column');
  await item(page, 'Move column right').click();
  await expect.poll(() => doc(page)).toContain('Right two | : Middle)');
  await openMenu(page, 'Middle');
  await group(page, 'Column');
  await item(page, 'Remove column, keep its blocks').click();
  await expect.poll(() => doc(page)).toContain('Right two, Middle)');
  await openMenu(page, 'Middle');
  await group(page, 'Column');
  await item(page, 'Remove all columns, keep blocks').click();
  await expect.poll(() => doc(page)).toBe('Before, Left one, Left two, Right one, Right two, Middle, After');
});

test('a block is turned into columns and tabs', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await openMenu(page, 'Before');
  await group(page, 'Turn into');
  await item(page, 'Tabs').click();
  await expect.poll(() => doc(page)).toContain('[Tab 1: Before], (60');
  // No columns within columns.
  await openMenu(page, 'Left one');
  await group(page, 'Turn into');
  await expect(item(page, 'Tabs')).toBeVisible();
  await expect(item(page, 'Columns')).toHaveCount(0);
});

test('tabs switch with pointer and keyboard and keep the text of each', async ({ page }) => {
  await open(page, '/blocks?fixture=tabs');
  await expect(text(page, 'Source one')).toBeHidden();
  await tab(page, 'Sources').click();
  await expect(text(page, 'Source one')).toBeVisible();
  await expect(text(page, 'Note one')).toBeHidden();
  expect(await doc(page)).toBe(TABS);
  await text(page, 'Source one').click();
  await page.keyboard.press('End');
  await page.keyboard.type('!');
  await expect.poll(() => doc(page)).toContain('Source one!');
  await tab(page, 'Notes').click();
  await page.keyboard.press('ControlOrMeta+z');
  // Undoing a change in a hidden tab shows it.
  await expect(text(page, 'Source one')).toBeVisible();
  expect(await doc(page)).toBe(TABS);
  await tab(page, 'Sources').focus();
  await page.keyboard.press('ArrowRight');
  await expect(tab(page, 'Notes')).toBeFocused();
  await expect(tab(page, 'Notes')).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('End');
  await expect(tab(page, 'Sources')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.type('In ');
  await expect.poll(() => doc(page)).toContain('In Source one');
});

test('tabs are added, renamed and removed', async ({ page }) => {
  await open(page, '/blocks?fixture=tabs');
  await editor(page).getByRole('button', { name: 'Add tab' }).click();
  await page.keyboard.type('Third');
  await expect.poll(() => doc(page)).toContain('Source one | Tab 3: Third]');
  await tab(page, 'Tab 3').click();
  await page.getByRole('textbox', { name: 'Tab name' }).fill('Plan');
  await page.keyboard.press('Enter');
  await expect.poll(() => doc(page)).toContain('Plan: Third]');
  await expect(tab(page, 'Plan')).toBeVisible();
  // A name also counts when the menu is left another way, but not with Escape.
  await tab(page, 'Plan').click();
  await page.getByRole('textbox', { name: 'Tab name' }).fill('Plans');
  await text(page, 'Before').click();
  await expect.poll(() => doc(page)).toContain('Plans: Third]');
  await tab(page, 'Plans').click();
  await page.keyboard.type('Nope');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('textbox', { name: 'Tab name' })).toHaveCount(0);
  expect(await doc(page)).toContain('Plans: Third]');
  // Removing what has content asks first.
  await tab(page, 'Plans').click();
  await item(page, 'Delete tab').click();
  expect(await doc(page)).toContain('Plans: Third]');
  await item(page, /^Delete “Plans”/).click();
  await expect.poll(() => doc(page)).toBe(TABS);
  await page.keyboard.press('ControlOrMeta+z');
  await expect(text(page, 'Third')).toBeVisible();
});

test('blocks are dragged onto a tab and into the tab it opens', async ({ page }) => {
  await open(page, '/blocks?fixture=tabs');
  const sources = (await tab(page, 'Sources').boundingBox())!;
  const at = [sources.x + 10, sources.y + sources.height / 2] as const;
  await drag(page, 'Before', ...at);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toMatch(/^\[Notes: Note one, Note two \| Sources: (Before, Source one|Source one, Before)\], After$/);
  await oneStep(page, TABS);
  await page.keyboard.press('ControlOrMeta+z');
  await tab(page, 'Notes').click();
  await drag(page, 'After', ...at);
  await expect(async () => {
    await page.mouse.move(at[0] + 2, at[1]);
    await page.mouse.move(...at);
    await expect(text(page, 'Source one')).toBeVisible({ timeout: 100 });
  }).toPass();
  const source = await box(page, 'Source one');
  await page.mouse.move(source.x + 24, source.y + source.height - 2, { steps: 5 });
  await page.mouse.move(source.x + 25, source.y + source.height - 2);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toBe('Before, [Notes: Note one, Note two | Sources: Source one, After], _');
});

test('a click below the blocks of a column continues that column', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await caret(page, text(page, 'Left two'));
  for (const line of ['a', 'b', 'c']) { await page.keyboard.press('Enter'); await page.keyboard.type(line); }
  const right = await box(page, 'Right two');
  await page.mouse.click(right.x + 60, right.y + right.height + 40);
  await page.keyboard.type('!');
  await expect.poll(() => doc(page)).toContain('Right two!)');
});

test('the controls of a block stay reachable across the gap between columns', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await text(page, 'Right one').hover();
  const uid = (await block(page, 'Right one').getAttribute('data-uid'))!;
  await expect(grip(page)).toHaveAttribute('data-dxeditor-drag', uid);
  const target = (await grip(page).boundingBox())!;
  const start = await box(page, 'Right one');
  await page.mouse.move(start.x + 5, start.y + start.height / 2);
  await page.mouse.move(target.x + target.width / 2, target.y + target.height / 2, { steps: 20 });
  await expect(grip(page)).toHaveAttribute('data-dxeditor-drag', uid);
  expect(target.x).toBeGreaterThan((await box(page, 'Left one')).x + (await box(page, 'Left one')).width);
});

test('columns stack and stay editable on a narrow screen', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await open(page, '/blocks?fixture=columns');
  const left = await box(page, 'Left two'), right = await box(page, 'Right one');
  expect(right.y).toBeGreaterThanOrEqual(left.y + left.height);
  expect(Math.abs(right.x - left.x)).toBeLessThan(2);
  await expect(page.getByRole('separator', { name: /Width of column/ })).toHaveCount(0);
  await text(page, 'Right two').click();
  await page.keyboard.press('End');
  await page.keyboard.type('!');
  await expect.poll(() => doc(page)).toContain('Right two!');
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  expect(wide).toBeLessThanOrEqual(0);
  const after = await box(page, 'Right one');
  await drag(page, 'Left one', after.x + 24, after.y + after.height - 2);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toContain('Left two | 40: Right one, Left one, Right two!)');
});

test('input methods compose at the borders of columns and tabs', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'Composition is driven through CDP');
  for (const [fixture, value, end, expected] of [
    ['columns', 'Left two', true, 'Left two日本 |'],
    ['columns', 'Right one', false, ': 日本Right one'],
    ['tabs', 'Note one', false, 'Notes: 日本Note one'],
  ] as const) {
    await open(page, `/blocks?fixture=${fixture}`);
    await caret(page, text(page, value), end);
    const session = await page.context().newCDPSession(page);
    await session.send('Input.imeSetComposition', { text: 'に', selectionStart: 1, selectionEnd: 1 });
    await session.send('Input.imeSetComposition', { text: '日本', selectionStart: 2, selectionEnd: 2 });
    await session.send('Input.insertText', { text: '日本' });
    await expect.poll(() => doc(page)).toContain(expected);
    await session.detach();
  }
});

test('copied columns paste whole, and as plain content elsewhere', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await text(page, 'Left one').click();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(editor(page).locator('[data-container=columns]')).toHaveAttribute('data-selected', '');
  const copied = await editor(page).evaluate(element => {
    const transfer = new DataTransfer();
    const event = new ClipboardEvent('copy', { bubbles: true, cancelable: true, clipboardData: transfer });
    Object.defineProperty(event, 'clipboardData', { value: transfer });
    element.dispatchEvent(event);
    return Object.fromEntries([...transfer.types].map(type => [type, transfer.getData(type)]));
  });
  expect(copied['text/plain'].split('\n')).toEqual(['Left one', 'Left two', 'Right one', 'Right two']);
  expect(copied['text/html'].replace(/ data-semantic-slice="[^"]*"/, '')).not.toContain('column');
  await text(page, 'After').click();
  await page.keyboard.press('End');
  await paste(page, copied);
  await expect.poll(() => doc(page)).toContain('After, (60: Left one, Left two | 40: Right one, Right two)');
  await page.keyboard.press('ControlOrMeta+z');
  await text(page, 'Right two').click();
  await page.keyboard.press('End');
  await paste(page, copied);
  await expect.poll(() => doc(page)).toContain('Right two, Left one, Left two, Right one, Right two), After');
});

test('columns are arranged with the keyboard alone', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await caret(page, text(page, 'Right one'));
  const choose = async (section: string, name: string) => {
    await page.keyboard.press('ControlOrMeta+/');
    const menu = page.getByRole('menu', { name: 'Block actions' });
    await expect(menu).toBeVisible();
    const title = menu.locator('summary', { hasText: new RegExp(`^${section}$`) });
    for (let i = 0; i < 20 && !await title.evaluate(e => e === document.activeElement); i++) await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowRight');
    const row = menu.getByRole('menuitem', { name, exact: true });
    await expect(row).toBeVisible();
    for (let i = 0; i < 20 && !await row.evaluate(e => e === document.activeElement); i++) await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await expect(menu).toHaveCount(0);
  };
  await choose('Column', 'Wider');
  await expect.poll(() => doc(page)).toContain('(55: Left one, Left two | 45: Right one');
  await choose('Column', 'Move column left');
  await expect.poll(() => doc(page)).toContain('(45: Right one, Right two | 55: Left one');
  // The text keeps the focus and its caret.
  await page.keyboard.type('!');
  await expect.poll(() => doc(page)).toContain('Right one!');
  await page.keyboard.press('ControlOrMeta+Shift+ArrowUp');
  await expect.poll(() => doc(page)).toContain('Before, Right one!, (45: Right two');
});

test('readers switch tabs but cannot change them', async ({ page }) => {
  await open(page, '/blocks?fixture=tabs');
  await page.getByRole('button', { name: 'Toggle read only' }).click();
  const content = page.locator('.dxeditor-engine__content').first();
  await content.getByRole('tab', { name: 'Sources' }).click();
  await expect(content.getByText('Source one')).toBeVisible();
  await expect(content.getByText('Note one')).toBeHidden();
  await page.keyboard.press('ArrowLeft');
  await expect(content.getByText('Note one')).toBeVisible();
  await page.keyboard.press('F2');
  await content.getByRole('tab', { name: 'Notes' }).click();
  await expect(page.getByRole('textbox', { name: 'Tab name' })).toHaveCount(0);
  await expect(content.getByRole('button', { name: 'Add tab' })).toHaveCount(0);
  await open(page, '/blocks?fixture=columns');
  await page.getByRole('button', { name: 'Toggle read only' }).click();
  await expect(content.getByText('Right one')).toBeVisible();
  await expect(page.getByRole('separator')).toHaveCount(0);
});

test('tabs work by touch and announce their state', async ({ browser, browserName }) => {
  test.skip(browserName === 'firefox', 'Firefox has no mobile emulation');
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  await open(page, '/blocks?fixture=tabs');
  await tab(page, 'Sources').tap();
  await expect(text(page, 'Source one')).toBeVisible();
  const panel = editor(page).getByRole('tabpanel');
  await expect(panel).toHaveCount(1);
  expect(await panel.getAttribute('aria-labelledby')).toBe(await tab(page, 'Sources').getAttribute('id'));
  expect(await tab(page, 'Sources').getAttribute('aria-controls')).toBe(await panel.getAttribute('id'));
  await text(page, 'Source one').tap();
  await page.keyboard.press('End');
  await page.keyboard.type('!');
  await expect.poll(() => doc(page)).toContain('Source one!');
  await context.close();
});

test('input methods replace a selection that crosses a border', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'Composition is driven through CDP');
  for (const [fixture, from, to, expected] of [
    ['columns', 'Left two', 'Right one', 'Before, (60: Left one, 日本 | 40: Right two), After'],
    ['tabs', 'Note two', 'After', 'Before, [Notes: Note one, 日本 | Sources: Source one], _'],
  ] as const) {
    await open(page, `/blocks?fixture=${fixture}`);
    const start = (await text(page, from).boundingBox())!, end = (await text(page, to).boundingBox())!;
    await page.mouse.move(start.x + 4, start.y + start.height / 2);
    await page.mouse.down();
    await page.mouse.move(end.x + 20, end.y + end.height / 2, { steps: 8 });
    await page.mouse.up();
    await expect(block(page, to)).toHaveAttribute('data-selected', '');
    const session = await page.context().newCDPSession(page);
    await session.send('Input.imeSetComposition', { text: 'に', selectionStart: 1, selectionEnd: 1 });
    await session.send('Input.imeSetComposition', { text: '日本', selectionStart: 2, selectionEnd: 2 });
    await session.send('Input.insertText', { text: '日本' });
    await expect.poll(() => doc(page)).toBe(expected);
    await expect(text(page, '日本')).toHaveText('日本');
    // Typing, shortcuts and changes from elsewhere work again.
    await page.keyboard.type('!');
    await expect.poll(() => doc(page)).toContain('日本!');
    for (let i = 0; i < 4 && await doc(page) !== (fixture === 'tabs' ? TABS : COLUMNS); i++) await page.keyboard.press('ControlOrMeta+z');
    expect(await doc(page)).toBe(fixture === 'tabs' ? TABS : COLUMNS);
    await page.getByRole('button', { name: 'Preserve document' }).click();
    await expect(editor(page)).toContainText('Preserved');
    await session.detach();
  }
  // The same for text of two blocks in one column.
  await open(page, '/blocks?fixture=columns');
  await caret(page, text(page, 'Left one'), false);
  await page.keyboard.press('Shift+ArrowDown');
  for (let i = 0; i < 5; i++) await page.keyboard.press('Shift+ArrowRight');
  const session = await page.context().newCDPSession(page);
  await session.send('Input.imeSetComposition', { text: '日本', selectionStart: 2, selectionEnd: 2 });
  await session.send('Input.insertText', { text: '日本' });
  await expect.poll(() => doc(page)).toBe('Before, (60: 日本two | 40: Right one, Right two), After');
  await expect(text(page, '日本')).toHaveText('日本two');
  await session.detach();
});

test('writers and readers reach every tab with the keyboard', async ({ page }) => {
  await open(page, '/blocks?fixture=tabs');
  await caret(page, text(page, 'Note one'));
  await page.keyboard.press('Alt+PageDown');
  await expect(text(page, 'Source one')).toBeVisible();
  await page.keyboard.type('New ');
  await expect.poll(() => doc(page)).toContain('Sources: New Source one');
  await page.keyboard.press('ControlOrMeta+/');
  const menu = page.getByRole('menu', { name: 'Block actions' });
  await menu.locator('summary', { hasText: /^Tab$/ }).click();
  await menu.getByRole('menuitem', { name: 'Previous tab' }).click();
  await expect(text(page, 'Note one')).toBeVisible();
  await page.keyboard.type('More ');
  await expect.poll(() => doc(page)).toContain('More Note one');
  // Readers move through the page as usual.
  const before = await doc(page);
  await page.getByRole('button', { name: 'Toggle read only' }).click();
  const content = page.locator('.dxeditor-engine__content').first();
  await expect(content).toHaveAttribute('contenteditable', 'false');
  await content.getByText('Before').click();
  const notes = content.getByRole('tab', { name: 'Notes' });
  for (let i = 0; i < 4 && !await notes.evaluate(e => e === document.activeElement); i++) await page.keyboard.press('Tab');
  await expect(notes).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(content.getByText('Source one')).toBeVisible();
  // Backwards: nothing follows the document on this page.
  for (let i = 0; i < 4 && await content.evaluate(e => e.contains(document.activeElement)); i++) await page.keyboard.press('Shift+Tab');
  expect(await content.evaluate(e => e.contains(document.activeElement))).toBe(false);
  expect(await doc(page)).toBe(before);
});

test('a tab opened to read it does not take the focus into the text', async ({ page }) => {
  await open(page, '/blocks?fixture=tabs');
  const writing = () => editor(page).evaluate(element => element === document.activeElement);
  await tab(page, 'Sources').click();
  await expect(text(page, 'Source one')).toBeVisible();
  expect(await writing()).toBe(false);
  // Text elsewhere keeps its caret, and what is typed doesn't go there unseen.
  await caret(page, text(page, 'Before'));
  await tab(page, 'Notes').click();
  await expect(text(page, 'Note one')).toBeVisible();
  await page.keyboard.type('x');
  expect(await doc(page)).toBe(TABS);
  // Writing in a tab goes on in the next one.
  await caret(page, text(page, 'Note one'));
  await tab(page, 'Sources').click();
  await page.keyboard.type('x');
  await expect.poll(() => doc(page)).toContain('xSource one');
});

test('a block dragged straight down past a nested list stays one block', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  await caret(page, text(page, 'After'));
  await page.keyboard.press('Enter');
  await page.keyboard.type('- One');
  for (const line of ['Two', 'Three']) {
    await page.keyboard.press('Enter');
    await page.keyboard.press('Tab');
    await page.keyboard.type(line);
  }
  const before = `${COLUMNS}, One {Two {Three}}`;
  await expect.poll(() => doc(page)).toBe(before);
  await text(page, 'Before').hover();
  const from = (await grip(page).boundingBox())!;
  const three = await box(page, 'Three');
  await drag(page, 'Before', from.x + from.width / 2, three.y + three.height - 3);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toContain('After, One {Two {Three, Before}}');
});

test('columns stack where the editor is narrow, and none are made there', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  const side = async () => (await box(page, 'Right one')).x > (await box(page, 'Left one')).x + 50;
  expect(await side()).toBe(true);
  await page.addStyleTag({ content: '.dxeditor { max-width: 480px !important; }' });
  await expect.poll(side).toBe(false);
  await expect(page.getByRole('separator', { name: /Width of column/ })).toHaveCount(0);
  const after = await box(page, 'After');
  await drag(page, 'Before', after.x + after.width - 6, after.y + after.height - 4);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toBe('(60: Left one, Left two | 40: Right one, Right two), After, Before');
  const right = await box(page, 'Right one');
  await drag(page, 'After', right.x + right.width - 6, right.y + right.height - 4);
  await page.mouse.up();
  await expect.poll(() => doc(page)).toContain('40: Right one, After, Right two)');
});

test('a touch selection goes on following the native one after the browser takes over', async ({ page }) => {
  await open(page, '/blocks?fixture=columns');
  const pointer = (type: string) => text(page, 'Left one').dispatchEvent(type, { pointerType: 'touch', pointerId: 7, isPrimary: true, bubbles: true });
  const select = (from: string, to: string) => editor(page).evaluate((root, [from, to]) => {
    const find = (value: string) => [...root.querySelectorAll('[data-inline-container]')].find(e => e.textContent === value)!.firstChild!;
    (root as HTMLElement).focus();
    window.getSelection()!.setBaseAndExtent(find(from), 1, find(to), 3);
  }, [from, to]);
  const selected = editor(page).locator('[data-selected]');
  // A long press starts the selection, then the browser cancels the pointer.
  await pointer('pointerdown');
  await select('Left one', 'Left one');
  await pointer('pointercancel');
  await select('Left one', 'Right one');
  await expect(block(page, 'Right one')).toHaveAttribute('data-selected', '');
  await select('Left one', 'Left two');
  await expect(selected).toHaveCount(0);
  // The keyboard ends that: a selected block stays one.
  await page.keyboard.press('Escape');
  await expect(selected).not.toHaveCount(0);
  await select('Left one', 'Left two');
  await page.waitForTimeout(100);
  await expect(selected).not.toHaveCount(0);
  // So does a document from elsewhere, which moves the native caret itself.
  await pointer('pointerdown');
  await select('Left one', 'Left one');
  await pointer('pointercancel');
  await select('Left one', 'Right one');
  await expect(block(page, 'Right one')).toHaveAttribute('data-selected', '');
  await page.getByRole('button', { name: 'Change first block elsewhere' }).evaluate((button: HTMLElement) => button.click());
  await page.waitForTimeout(100);
  await expect(block(page, 'Right one')).toHaveAttribute('data-selected', '');
});
