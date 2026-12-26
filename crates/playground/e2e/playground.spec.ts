import { expect, test, type Locator, type Page } from '@playwright/test';

async function openStory(page: Page, id: string, title: string) {
  await page.goto(`?story=${id}`);
  await expect(page.getByRole('heading', { name: title, exact: true, level: 1 })).toBeVisible();
}

test('crate navigation, shareable routes, history, search, theme, and reset', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.goto('./');
  await expect(page.getByRole('navigation', { name: 'Component stories' }).getByRole('link', { name: 'Buttons', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Primary', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('Total clicks: 1');
  await page.getByRole('button', { name: 'Reset story' }).click();
  await expect(page.getByRole('status')).toContainText('Total clicks: 0');
  await page.getByRole('link', { name: 'Graph layouts', exact: true }).click();
  await expect(page).toHaveURL(/\/dxutil\/\?story=graph$/);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Graph layouts', level: 1 })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole('heading', { name: 'Buttons', level: 1 })).toBeVisible();
  await page.getByLabel('Find a story').fill('dxeditor');
  await expect(page.getByRole('navigation').getByRole('link')).toHaveCount(2);
  await page.getByLabel('Find a story').fill('no-such-story');
  await expect(page.getByRole('status').filter({ hasText: 'No stories match' })).toBeVisible();
  await page.getByLabel('Find a story').fill('');
  await page.getByRole('button', { name: 'Dark theme' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.getByText('Story source · Rust', { exact: true }).click();
  await expect(page.locator('.source-panel pre')).toContainText('pub fn Buttons');
  expect(errors).toEqual([]);
});

test('button controls and live input state', async ({ page }) => {
  await openStory(page, 'buttons', 'Buttons');
  await page.getByLabel('Size', { exact: true }).selectOption('lg');
  await expect(page.getByRole('button', { name: 'Primary', exact: true })).toHaveAttribute('data-size', 'lg');
  await page.getByLabel('Disabled', { exact: true }).check();
  await expect(page.getByRole('button', { name: 'Primary', exact: true })).toBeDisabled();
  await openStory(page, 'inputs', 'Inputs & feedback');
  await page.getByLabel('Project name').fill('Ship it');
  await expect(page.locator('.state-card')).toContainText('Ship it');
  await page.getByRole('switch').click();
  await expect(page.getByRole('switch')).toHaveAttribute('aria-checked', 'false');
  const slider = page.getByRole('slider');
  await slider.focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('.state-card')).toContainText('66%');
});

test('dialog keyboard dismissal and confirmation', async ({ page }) => {
  await openStory(page, 'dialog', 'Dialog');
  await page.getByRole('button', { name: 'Open dialog' }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toBeHidden();
  await page.getByRole('button', { name: 'Open dialog' }).click();
  await page.getByRole('button', { name: 'Confirm share' }).click();
  await expect(page.getByRole('status')).toContainText('Confirmed');
});

test('Tab goes around in a dialog, past what cannot take the focus', async ({ page }) => {
  await openStory(page, 'dialog', 'Dialog');
  await page.getByRole('button', { name: 'Open dialog' }).click();
  const dialog = page.getByRole('dialog');
  const stops = [
    dialog.getByText('More options'),
    dialog.getByRole('button', { name: 'Cancel' }),
    dialog.getByRole('button', { name: 'Confirm share' }),
  ];
  const around = async (stops: Locator[]) => {
    await stops[0].focus();
    for (const stop of [...stops.slice(1), stops[0]]) {
      await page.keyboard.press('Tab');
      await expect(stop).toBeFocused();
    }
    for (const stop of [...stops].reverse()) {
      await page.keyboard.press('Shift+Tab');
      await expect(stop).toBeFocused();
    }
  };
  await around(stops);
  await page.keyboard.press('Enter');
  await around([stops[0], dialog.getByLabel('Message'), ...stops.slice(1)]);
});

test('virtualized list jumps without mounting all rows', async ({ page }) => {
  await openStory(page, 'virtual-list', 'Virtual list');
  await page.getByRole('button', { name: 'Jump to row 9,000' }).click();
  const row = page.getByRole('button').filter({ hasText: 'Project activity 9000' });
  await expect(row).toBeVisible();
  await row.click();
  await expect(page.getByRole('status')).toContainText('Selected row 9000');
  expect(await page.locator('.virtual-row').count()).toBeLessThan(100);
});

test('Markdown controlled replacement and composer submission', async ({ page }) => {
  await openStory(page, 'markdown', 'Markdown notes');
  await expect(page.locator('[data-testid="markdown-editor"] [contenteditable="true"]').first()).toBeVisible();
  await expect(page.locator('.editor-surface strong')).toHaveText('rich text');
  await expect(page.locator('.editor-surface').getByRole('link', { name: 'Dioxus', exact: true })).toHaveAttribute('href', 'https://dioxuslabs.com');
  await page.getByRole('button', { name: 'Load checklist' }).click();
  await expect(page.locator('.editor-surface')).toContainText('Release checklist');
  await openStory(page, 'composer', 'Message composer');
  const composer = page.getByRole('textbox', { name: 'Compose a message' });
  await composer.fill('A message from the playground');
  await composer.press('Control+Enter');
  await expect(page.locator('.message')).toContainText('A message from the playground');
});

test('graph layout controls, node insertion, and keyboard selection', async ({ page }) => {
  await openStory(page, 'graph', 'Graph layouts');
  await expect(page.locator('.project-node')).toHaveCount(9);
  await page.getByLabel('Layout', { exact: true }).selectOption('radial');
  await page.getByRole('button', { name: 'Add node' }).click();
  await expect(page.locator('.project-node')).toHaveCount(10);
  await page.locator('.controls-strip').getByRole('button', { name: 'Fit graph', exact: true }).click();
  const root = page.getByRole('button', { name: 'Your next project', exact: true });
  await root.focus();
  await root.press('Space');
  await expect(page.getByRole('status').filter({ hasText: 'Selected: project' })).toBeVisible();
});

test('form validation prevents invalid submission and reset clears saved state', async ({ page }) => {
  await openStory(page, 'form', 'Validation & submission');
  await page.getByLabel('Display name').focus();
  await page.getByLabel('Email address').focus();
  await expect(page.getByText('Enter a name with at least 2 characters.', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Save profile' }).click();
  await expect(page.getByText('Enter a name with at least 2 characters.', { exact: true })).toBeVisible();
  await page.getByLabel('Display name').fill('Ada Lovelace');
  await page.getByLabel('Email address').fill('ada@example.org');
  await page.getByRole('button', { name: 'Save profile' }).click();
  await expect(page.getByRole('status')).toContainText('Saved locally');
  await expect(page.getByRole('status')).toContainText('Ada Lovelace');
  await page.getByRole('button', { name: 'Reset form' }).click();
  await expect(page.getByLabel('Display name')).toHaveValue('');
  await expect(page.getByRole('status')).toContainText('No profile saved yet');
});

test('terminal writes and read-only code highlighting', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await openStory(page, 'terminal', 'ANSI terminal');
  await expect(page.locator('.dxterm')).toBeVisible();
  await page.getByRole('button', { name: 'Send sample log' }).click();
  await expect(page.locator('.state-line[role="status"]')).toContainText('Sample log sent');
  await page.locator('.dxterm-input').focus();
  await page.keyboard.type('hello');
  await expect(page.locator('.state-line[role="status"]')).toContainText('Echoed');
  await page.getByLabel('Font size').selectOption('18');
  await page.getByRole('button', { name: 'Narrow preview' }).click();
  await expect(page.locator('.preview')).toHaveClass(/narrow/);
  await openStory(page, 'code', 'Code viewer');
  await expect(page.locator('.dxhighlight')).toBeVisible();
  await expect(page.locator('.dxhighlight-line').first()).toBeVisible();
  await expect(page.locator('.dxhighlight .tok-keyword').first()).toBeVisible();
  await page.getByLabel('Language').selectOption('app.ts');
  await expect(page.locator('.dxhighlight')).toContainText('interface Project');
  await expect(page.locator('.dxhighlight .tok-type').first()).toBeVisible();
  await page.getByLabel('Language').selectOption('package.json');
  await expect(page.locator('.dxhighlight')).toContainText('playground');
  await expect(page.locator('.dxhighlight .tok-string').first()).toBeVisible();
  await page.getByRole('button', { name: 'Go to line 3' }).click();
  await expect(page.locator('.dxhighlight-line[data-line="3"]')).toHaveAttribute('data-target', 'true');
  await page.getByRole('link', { name: 'Buttons', exact: true }).click();
  expect(errors).toEqual([]);
});

test('responsive preview and keyboard skip link', async ({ page }, testInfo) => {
  await page.goto('./');
  await expect(page.getByRole('heading', { name: 'Buttons', level: 1 })).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('link', { name: 'Skip to story' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('main')).toBeFocused();
  await page.screenshot({ path: testInfo.outputPath('desktop.png'), fullPage: true });
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.getByRole('button', { name: 'Primary', exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await page.screenshot({ path: testInfo.outputPath('mobile.png'), fullPage: true });
});

test('form fields bind labels, drafts, and errors', async ({ page }) => {
  await openStory(page, 'form-fields', 'Form fields');
  const name = page.getByRole('textbox', { name: 'Name', exact: true });
  const age = page.getByLabel('Age', { exact: true });
  await name.focus();
  await age.focus();
  await expect(page.getByText('Enter your name.', { exact: true })).toBeVisible();
  await expect(name).toHaveAttribute('aria-invalid', 'true');
  await expect(name).toHaveAttribute('aria-describedby', /signup-name-errors/);
  await age.fill('1x');
  await name.focus();
  await expect(age).toHaveValue('1x');
  await expect(age).toHaveAttribute('aria-invalid', 'true');
  await expect(page.locator('#signup-age-errors')).toContainText('invalid number:');
  const password = page.getByLabel('Password', { exact: true });
  await password.fill('a password');
  await page.getByRole('button', { name: 'Show password', exact: true }).click();
  await expect(password).toHaveAttribute('type', 'text');
  await expect(password).toHaveValue('a password');
  await page.getByText('Send me updates', { exact: true }).click();
  await expect(page.getByRole('checkbox', { name: 'Send me updates' })).toHaveAttribute('aria-checked', 'true');
  await page.getByLabel('Plan', { exact: true }).selectOption('1');
  await expect(page.locator('.state-card')).toContainText('Team');
  await expect(page.locator('.dx-select-trigger')).toContainText('Team');
  await expect(page.locator('.dx-select-trigger')).toHaveAttribute('aria-labelledby', /dx-field-.*-label dx-field-/);
  await name.fill('Ada Lovelace');
  await age.fill('37');
  await page.getByRole('button', { name: 'Save account', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('Saved locally: Ada Lovelace (Team)');
  await age.fill('bad');
  await page.getByRole('button', { name: 'Reset fields', exact: true }).click();
  await expect(name).toHaveValue('');
  await expect(age).toHaveValue('');
  await expect(password).toHaveValue('');
  await expect(page.locator('.dx-field-errors li')).toHaveCount(0);
  await expect(name).not.toHaveAttribute('aria-invalid', 'true');
});


test('manual fields preserve accessibility and controlled actions handle obsolete completions', async ({ page }, testInfo) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await openStory(page, 'actions-fields', 'Fields & async actions');
  const title = page.getByRole('textbox', { name: 'Note title', exact: true });
  const notes = page.getByRole('textbox', { name: 'Notes', exact: true });
  await page.getByText(/^Note title/).click();
  await expect(title).toBeFocused();
  await expect(title).toHaveAttribute('aria-describedby', 'manual-name-description');
  await page.getByLabel('Show title error').check();
  await expect(title).toHaveAttribute('aria-invalid', 'true');
  await expect(title).toHaveAttribute('aria-describedby', 'manual-name-description manual-name-errors');
  await notes.fill('My draft');
  await page.getByLabel('Read-only fields').check();
  await expect(title).not.toBeEditable();
  await expect(notes).not.toBeEditable();
  await expect(notes).toHaveValue('My draft');
  await page.getByLabel('Read-only fields').uncheck();
  await page.getByLabel('Disable fields and actions').check();
  await expect(title).toBeDisabled();
  await expect(notes).toBeDisabled();
  await page.getByLabel('Disable fields and actions').uncheck();
  await page.getByRole('button', { name: 'Save note', exact: true }).click();
  const saving = page.getByRole('button', { name: 'Saving…', exact: true });
  await expect(saving).toBeDisabled();
  await expect(saving).toHaveAttribute('aria-busy', 'true');
  await expect(page.locator('#manual-submissions')).toHaveText('0');
  await page.getByRole('button', { name: 'Finish saving', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Save note', exact: true })).toBeEnabled();
  const copy = page.getByRole('button', { name: 'Copy title', exact: true });
  await copy.click();
  await expect(copy).toBeDisabled();
  await expect(page.locator('#manual-copy-count')).toHaveText('1');
  await expect(page.locator('#manual-copy-value')).toHaveText('Release notes');
  await title.fill('New title');
  await expect(copy).toBeEnabled();
  await copy.click();
  await expect(page.locator('#manual-copy-count')).toHaveText('2');
  await page.getByRole('button', { name: 'Complete oldest copy' }).click();
  await expect(copy).toBeDisabled();
  await page.getByRole('button', { name: 'Fail oldest copy' }).click();
  await expect(copy).toBeEnabled();
  await page.screenshot({ path: testInfo.outputPath('copy-failed.png'), fullPage: true });
  await copy.click();
  await page.getByRole('button', { name: 'Complete oldest copy' }).click();
  await expect(page.getByRole('button', { name: 'Copied', exact: true })).toBeEnabled();
  await title.fill('Another title');
  await expect(copy).toBeEnabled();
  await expect(page.getByRole('button', { name: 'Copied', exact: true })).toHaveCount(0);
  await expect(page.locator('#manual-submissions')).toHaveText('0');
  await page.getByRole('button', { name: 'Review deletion', exact: true }).click();
  const alert = page.getByTestId('manual-alert');
  await expect(alert.getByRole('alertdialog')).toBeVisible();
  await page.getByRole('button', { name: 'Keep note', exact: true }).click();
  await expect(alert).toBeHidden();
  await page.getByRole('button', { name: 'Review deletion', exact: true }).click();
  await expect(alert.getByRole('alertdialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(alert).toBeHidden();
  expect(errors).toEqual([]);
});

test('core button: pending, blocked, toggle, link, form and focus', async ({ page }) => {
  await openStory(page, 'core-button', 'Core button');
  const story = page.locator('.core-ground');
  const status = story.getByRole('status');
  const save = story.getByRole('button', { name: 'Save changes' });
  const width = async () => (await save.boundingBox())!.width;
  const before = await width();
  await save.click();
  await expect(save).toHaveAttribute('aria-busy', 'true');
  await expect(save).toBeFocused();
  expect(await width()).toBeCloseTo(before, 1);
  await page.keyboard.press('Enter');
  await expect(status).toContainText('Clicks: 1,');
  await story.getByRole('button', { name: 'Finish' }).click();

  // Reachable, since it says why, but without effect.
  const share = story.getByRole('button', { name: 'Share' });
  await share.focus();
  await expect(share).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(status).toContainText('Clicks: 1,');

  await story.getByRole('button', { name: 'Watching' }).click();
  await expect(story.getByRole('button', { name: 'Pinned' })).toHaveAttribute('aria-pressed', 'true');

  await story.getByRole('button', { name: 'Focus Send' }).click();
  await expect(story.getByRole('button', { name: 'Send', exact: true })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(status).toContainText('sent: 1');

  await expect(story.getByRole('link', { name: 'Not for you' })).not.toHaveAttribute('href', /./);
  const [tab] = await Promise.all([page.waitForEvent('popup'), story.getByRole('link', { name: 'Badges in a new tab' }).click()]);
  await tab.close();
  await expect(page.getByRole('heading', { name: 'Core button', level: 1 })).toBeVisible();
  await story.getByRole('link', { name: 'Badges', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Badge and count', level: 1 })).toBeVisible();
});

test('segmented: keys, refusal, links and scrolling into view', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openStory(page, 'core-segmented', 'Segmented');
  const story = page.locator('.core-ground');
  const status = story.getByRole('status');
  const six = story.getByRole('radiogroup', { name: 'Six' });
  await six.getByRole('radio', { name: 'Table' }).focus();
  await page.keyboard.press('End');
  const last = six.getByRole('radio', { name: 'Gallery' });
  await expect(last).toBeFocused();
  await expect(last).toHaveAttribute('aria-checked', 'true');
  await expect(last).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('ArrowRight');
  await expect(status).toContainText('Cards');

  const counts = story.getByRole('radiogroup', { name: 'Counts' });
  await counts.getByRole('radio', { name: 'Waiting' }).click();
  await page.keyboard.press('ArrowRight');
  await expect(status).toContainText('Table');

  // A refused change is not shown, and can be asked for again.
  await story.getByRole('button', { name: 'Locked' }).click();
  await six.getByRole('radio', { name: 'List' }).click();
  await expect(six.getByRole('radio', { name: 'List' })).toHaveAttribute('aria-checked', 'false');
  await story.getByRole('button', { name: 'Locked' }).click();
  await six.getByRole('radio', { name: 'List' }).click();
  await expect(status).toContainText('List');

  const links = story.getByRole('navigation', { name: 'Stories' });
  await expect(links.getByRole('link', { name: 'Segmented' })).toHaveAttribute('aria-current', 'page');
  await links.getByRole('link', { name: 'Buttons' }).click();
  await expect(page.getByRole('heading', { name: 'Core button', level: 1 })).toBeVisible();
});

test('popover: whole in a clipped pane, nested Escape, focus and the page around', async ({ page }) => {
  await openStory(page, 'core-popover', 'Popover');
  const story = page.locator('.core-ground');
  const button = (name: string) => story.getByRole('button', { name, exact: true });
  await button('Filter').click();
  const filters = page.getByRole('dialog', { name: 'Filters' });
  await expect(button('Filter')).toHaveAttribute('aria-expanded', 'true');
  await expect(filters).toBeFocused();
  // Tab goes around in it.
  await page.keyboard.press('Shift+Tab');
  await expect(filters.getByRole('button', { name: 'Done' })).toBeFocused();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(filters.getByRole('checkbox', { name: 'Only mine' })).toBeFocused();

  const sort = filters.getByRole('button', { name: 'Sort by' });
  await sort.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menu', { name: 'Sort by' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(sort).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(filters).toHaveCount(0);
  await expect(button('Filter')).toBeFocused();

  // Its button closes it again, and so does a press outside.
  await button('Start').click();
  await expect(page.getByRole('dialog', { name: 'Start' })).toBeVisible();
  await button('Start').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);

  await button('Details 3').click();
  const details = page.getByRole('dialog', { name: 'Details 3' });
  await expect(details).toBeInViewport({ ratio: 1 });
  await expect(details).not.toHaveAttribute('data-placing');
  const box = (await details.boundingBox())!;
  const pane = (await page.locator('.core-clip').boundingBox())!;
  expect(box.y < pane.y || box.y + box.height > pane.y + pane.height).toBe(true);
  const isOnTop = ([x, y]: number[]) => !!document.elementFromPoint(x, y)?.closest('[role=dialog]');
  expect(await page.evaluate(isOnTop, [box.x + 4, box.y + 8])).toBe(true);
  expect(await page.evaluate(isOnTop, [box.x + box.width - 4, box.y + box.height - 8])).toBe(true);
  // It follows its button, and a click in it does not reach the row.
  await page.locator('.core-clip').evaluate((node) => node.scrollBy(0, 20));
  await expect.poll(async () => Math.round((await details.boundingBox())!.y - box.y)).toBe(-20);
  await details.getByText('It is whole').click();
  await expect(story.getByRole('status')).toHaveText('Row clicks: 1');
  await story.getByRole('heading', { name: 'Near the edges' }).click();
  await expect(details).toHaveCount(0);
});

test('keep_selection: the text keeps focus, caret and marked words', async ({ page }) => {
  await openStory(page, 'core-popover', 'Popover');
  const text = page.getByRole('textbox', { name: 'Text to mark' });
  await text.dblclick({ position: { x: 60, y: 18 } });
  const bar = page.getByRole('toolbar', { name: 'Format' });
  const marked = () => page.evaluate(() => getSelection()!.toString().trim());
  const words = await marked();
  expect(words).not.toBe('');
  await bar.getByRole('button', { name: 'Bold' }).click();
  await expect(page.getByText('Used: Bold')).toBeVisible();
  await expect(text).toBeFocused();
  expect(await marked()).toBe(words);

  await openStory(page, 'core-menu', 'Menu');
  const slash = page.getByRole('textbox', { name: 'Text with a slash menu' });
  await slash.focus();
  await page.keyboard.press('Control+End');
  await page.keyboard.type('/');
  const menu = page.getByRole('menu', { name: 'Insert' });
  await expect(menu).toBeVisible();
  await expect(slash).toBeFocused();
  const active = async () => page.evaluate(
    (id) => document.getElementById(id!)?.textContent, await slash.getAttribute('aria-activedescendant'));
  await expect.poll(active).toBe('Heading');
  await page.keyboard.press('ArrowDown');
  await expect.poll(active).toBe('List');
  await page.keyboard.type('q');
  await expect(slash).toHaveAttribute('aria-expanded', 'true');
  await expect(menu.getByRole('menuitem')).toHaveCount(1);
  await expect.poll(active).toBe('Quote');
  await page.keyboard.press('Enter');
  await expect(menu).toHaveCount(0);
  await expect(page.getByText('Inserted: Quote')).toBeVisible();
  await page.keyboard.type('!');
  await expect(slash).toHaveText('Type a slash after this: /q!');
  await page.keyboard.type('/');
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await expect(slash).toBeFocused();
});

test('menu: keys, typing, submenu, settings, reasons and context menu', async ({ page }) => {
  await openStory(page, 'core-menu', 'Menu');
  const story = page.locator('.core-ground');
  const status = story.getByRole('status');
  const note = story.getByRole('button', { name: 'Note', exact: true });
  const menu = page.getByRole('menu', { name: 'Note' });
  const active = () => page.evaluate(() => {
    const id = document.activeElement?.getAttribute('aria-activedescendant');
    return id ? document.getElementById(id)?.querySelector('.dxc-menu-label')?.textContent : null;
  });
  const isActive = (label: string) => expect.poll(active).toBe(label);

  await note.focus();
  await page.keyboard.press('Enter');
  await isActive('Rename');
  await page.keyboard.press('ArrowUp');
  await isActive('Delete');
  await page.keyboard.press('ArrowUp');
  await isActive('Archive');
  await page.keyboard.press('Enter');
  await expect(menu).toBeVisible();
  await page.keyboard.press('Home');
  await page.keyboard.type('mo');
  await isActive('Move to');
  await page.keyboard.press('ArrowRight');
  await isActive('Inbox');
  await page.keyboard.press('End');
  await page.keyboard.press('ArrowRight');
  await isActive('Garden');
  await page.keyboard.press('Escape');
  await isActive('Projects');
  await page.keyboard.press('ArrowLeft');
  await isActive('Move to');
  await expect(menu).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(status).toContainText('Reading list');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(note).toBeFocused();

  // A setting stays open.
  await note.click();
  const pinned = menu.getByRole('menuitemcheckbox', { name: 'Pinned' });
  await expect(pinned).toHaveAttribute('aria-checked', 'true');
  await pinned.click();
  await expect(pinned).toHaveAttribute('aria-checked', 'false');
  await menu.getByRole('menuitemradio', { name: 'Comfortable' }).click();
  await expect(menu.getByRole('menuitemradio', { name: 'Compact' })).toHaveAttribute('aria-checked', 'false');
  // The pointer opens a submenu by resting on its row.
  await menu.getByRole('menuitem', { name: 'Move to' }).hover();
  await page.getByRole('menu', { name: 'Move to' }).getByRole('menuitem', { name: 'Inbox' }).click();
  await expect(status).toContainText('Inbox');

  const row = page.locator('.core-clip-row').nth(1);
  await row.click({ button: 'right', position: { x: 60, y: 20 } });
  const context = page.getByRole('menu', { name: 'Row', exact: true });
  await context.getByRole('menuitem', { name: 'Archive' }).click();
  await expect(status).toContainText('Archive, row clicks: 0');
  await row.focus();
  await page.keyboard.press('Shift+F10');
  await expect(context).toBeFocused();
  await isActive('Rename');
  await expect(context).not.toHaveAttribute('data-placing');
  const near = (await context.boundingBox())!.x - (await row.boundingBox())!.x;
  expect(Math.abs(near)).toBeLessThan(80);
  await page.keyboard.press('Tab');
  await expect(context).toHaveCount(0);
  await expect(row).toBeFocused();

  // Closed and opened with one press: the items are those of the second row.
  await row.click({ button: 'right', position: { x: 60, y: 8 } });
  await expect(context.getByText('Row 2', { exact: true })).toBeVisible();
  await page.locator('.core-clip-row').nth(0).click({ button: 'right', position: { x: 20, y: 8 } });
  await expect(context.getByText('Row 1', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');

  // The straight way into a submenu crosses the rows below, and it stays.
  await note.click();
  const move = menu.getByRole('menuitem', { name: 'Move to' });
  await move.hover();
  const sub = page.getByRole('menu', { name: 'Move to' });
  await expect(sub).not.toHaveAttribute('data-placing');
  const from = (await move.boundingBox())!;
  const to = (await sub.getByRole('menuitem', { name: 'Projects' }).boundingBox())!;
  await page.mouse.move(from.x + from.width - 30, from.y + from.height + 6);
  await page.mouse.move(to.x + 20, to.y + 10, { steps: 3 });
  await page.waitForTimeout(400);
  await expect(sub).toBeVisible();
  await expect(page.getByRole('menu', { name: 'Projects' })).toBeVisible();
  // So does the way onto its edge, where no row is.
  await page.keyboard.press('Escape');
  await page.mouse.move(from.x + from.width - 30, from.y + from.height + 6);
  const edge = (await sub.boundingBox())!;
  await page.mouse.move(edge.x + edge.width / 2, edge.y + 2);
  await page.waitForTimeout(400);
  await expect(sub).toBeVisible();
  await page.mouse.move(to.x + 20, to.y + 10);
  await expect(page.getByRole('menu', { name: 'Projects' })).toBeVisible();
  for (const left of [2, 1, 0]) {
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toHaveCount(left);
  }

  // A browser that does not focus a clicked button, as Safari.
  await page.evaluate(() => {
    (document.activeElement as HTMLElement).blur();
    document.addEventListener('mousedown', event => event.preventDefault(), { once: true });
  });
  await note.click();
  await expect(menu).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(note).toBeFocused();

  await note.click();
  await page.keyboard.down('Control');
  await menu.getByRole('menuitem', { name: 'Open the badges' }).click();
  await page.keyboard.up('Control');
  await expect(status).toContainText('Badges beside');
  await note.click();
  await expect(menu.getByRole('menuitem', { name: 'Share with' })).toHaveAttribute('aria-disabled', 'true');
  await menu.getByRole('menuitem', { name: 'Open the badges' }).click();
  await expect(page.getByRole('heading', { name: 'Badge and count', level: 1 })).toBeVisible();
});

test('tooltip: after a wait, at once with the keyboard, gone on a press', async ({ page }) => {
  await openStory(page, 'core-tooltip', 'Tooltip');
  const story = page.locator('.core-ground');
  const tooltip = page.getByRole('tooltip');
  await story.getByRole('button', { name: 'Duplicate' }).hover();
  await expect(tooltip).toHaveText('Duplicate with all its tasks');
  await page.mouse.down();
  await expect(tooltip).toHaveCount(0);
  await page.mouse.up();
  await expect(story.getByRole('status')).toHaveText('Clicks: 1');
  await page.mouse.move(0, 0);
  await page.waitForTimeout(600);
  await page.keyboard.press('Tab');
  await expect(tooltip).toHaveText('Move');
  await page.keyboard.press('Shift+Tab');
  await expect(tooltip).toHaveText('Duplicate with all its tasks');
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test('small buttons side by side do not take the taps of each other', async ({ page }) => {
    await openStory(page, 'core-icon-button', 'Core icon button');
    const buttons = page.locator('.core-toolbar').getByRole('button');
    await buttons.first().scrollIntoViewIfNeeded();
    const boxes = await Promise.all((await buttons.all()).map(async button => (await button.boundingBox())!));
    for (const [index, box] of boxes.entries()) {
      expect(box.width).toBeGreaterThanOrEqual(40);
      for (const [x, y] of [[box.x + 1, box.y + 1], [box.x + box.width - 1, box.y - 5], [box.x + box.width / 2, box.y + box.height + 5]]) {
        const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest('button')?.getAttribute('aria-label'), [x, y]);
        expect(hit).toBe(await buttons.nth(index).getAttribute('aria-label'));
      }
    }
  });

  test('overlays are sheets, a long press opens the menu, touch shows no tooltip', async ({ page }) => {
    await openStory(page, 'core-menu', 'Menu');
    const story = page.locator('.core-ground');
    await story.getByRole('button', { name: 'Note', exact: true }).tap();
    const menu = page.getByRole('menu', { name: 'Note' });
    const bottom = async () => {
      const box = (await menu.boundingBox())!;
      return [Math.round(box.x), Math.round(box.width), Math.round(box.y + box.height)];
    };
    await expect.poll(bottom).toEqual([0, 390, 844]);
    expect((await menu.getByRole('menuitem', { name: 'Rename' }).boundingBox())!.height).toBeGreaterThanOrEqual(44);
    await menu.getByRole('menuitem', { name: 'Move to' }).tap();
    await page.getByRole('button', { name: 'Back' }).tap();
    await expect(page.getByRole('menu')).toHaveCount(1);
    // A tap on the dark ground closes it and nothing else.
    await page.touchscreen.tap(200, 40);
    await expect(menu).toHaveCount(0);

    const row = page.locator('.core-clip-row').first();
    await row.scrollIntoViewIfNeeded();
    const box = (await row.boundingBox())!;
    const touch = await page.context().newCDPSession(page);
    await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: box.x + 30, y: box.y + 20 }] });
    await expect(page.getByRole('menu', { name: 'Row', exact: true })).toBeVisible();
    await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await page.getByRole('menuitem', { name: 'Archive' }).tap();
    await expect(story.getByRole('status')).toContainText('Archive, row clicks: 0');

    await openStory(page, 'core-tooltip', 'Tooltip');
    await story.getByRole('button', { name: 'Duplicate' }).tap();
    await expect(story.getByRole('status')).toHaveText('Clicks: 1');
    await page.waitForTimeout(600);
    await expect(page.getByRole('tooltip')).toHaveCount(0);
    await story.getByRole('button', { name: 'Share' }).tap({ force: true });
    await expect(page.getByRole('tooltip')).toHaveText('Only the owner can share it');
  });
});

test('dialog: focus, a refused close, messages in it, failure and retry', async ({ page }) => {
  await openStory(page, 'core-dialog', 'Core dialog');
  const story = page.locator('.core-ground');
  const edit = story.getByRole('button', { name: 'Edit collection' });
  const dialog = page.getByRole('dialog', { name: 'Edit collection' });
  const name = dialog.getByRole('textbox', { name: 'Name' });
  await edit.click();
  await expect(name).toBeFocused();
  // The innermost overlay closes first.
  await dialog.getByRole('button', { name: 'Kind: List' }).click();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(dialog).toBeVisible();
  // Its button works, although nothing outside of the dialog can be used.
  await dialog.getByRole('button', { name: 'Who else' }).click();
  await page.getByRole('button', { name: 'Tell them' }).click();
  await expect(page.getByRole('region', { name: 'Notifications' })).toHaveText('Told them');

  await name.fill('Kitchen');
  await page.keyboard.press('Escape');
  const question = page.getByRole('alertdialog', { name: 'Leave without saving?' });
  await expect(question).toBeVisible();
  // A press outside is no answer.
  await page.mouse.click(5, 400);
  await expect(question).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(question).toHaveCount(0);
  await expect(name).toBeFocused();
  await expect(name).toHaveValue('Kitchen');
  await page.mouse.click(5, 400);
  await question.getByRole('button', { name: 'Leave' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(edit).toBeFocused();

  // Without a field that wants the focus the dialog has it, not its close button.
  await story.getByRole('button', { name: 'Choose entries' }).click();
  const isPanel = () => page.evaluate(() => document.activeElement?.className);
  await expect.poll(isPanel).toBe('dxc-panel');
  await page.getByRole('dialog').getByRole('button', { name: 'Close' }).first().click();

  await story.getByRole('button', { name: 'Delete Kitchen' }).click();
  const remove = page.getByRole('alertdialog').getByRole('button', { name: 'Delete' });
  await remove.click();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('alertdialog').getByText('Nothing was deleted')).toBeVisible();
  await remove.click();
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  await expect(story.getByText('Deleted', { exact: true })).toBeVisible();
});

test('toast: time, pause, group, action and waiting ones', async ({ page }) => {
  await openStory(page, 'core-toast', 'Core toast');
  const story = page.locator('.core-ground');
  const send = (name: string) => story.getByRole('button', { name, exact: true }).click();
  const list = page.getByRole('region', { name: 'Notifications' });
  await send('Done');
  await expect(list).toContainText('Copied');
  await expect(page.getByRole('status').filter({ hasText: 'Copied' })).toHaveCount(1);
  await list.getByText('Copied').hover();
  await page.waitForTimeout(5_000);
  await expect(list).toContainText('Copied');
  await page.mouse.move(5, 500);
  await expect(list).toHaveCount(0);

  await send('Save again');
  await send('Save again');
  await expect(list.getByRole('group')).toHaveCount(1);
  await expect(list).toContainText('2');
  await send('Delete');
  await list.getByRole('button', { name: 'Undo' }).click();
  await expect(story.getByText('Restored: 1')).toBeVisible();
  await page.mouse.move(5, 500);
  await expect(list).toHaveCount(0);

  // Errors stay, and leave a place for what comes later.
  await send('Five at once');
  await expect(list.getByRole('group')).toHaveCount(2);
  await expect(list).toContainText('File 5');
  await expect(list).toContainText('3 more');
  await send('Delete');
  await expect(list.getByRole('group')).toHaveCount(3);
  await list.getByRole('button', { name: 'Undo' }).click();
  await expect(story.getByText('Restored: 2')).toBeVisible();
  await page.waitForTimeout(500);
  await list.getByRole('button', { name: 'Close', exact: true }).last().click();
  await expect(list).toContainText('File 3');
  await expect(list).toContainText('2 more');
  await list.getByRole('button', { name: 'Show all' }).click();
  await expect(list.getByRole('group')).toHaveCount(4);
  await list.getByRole('button', { name: 'Show fewer' }).click();
  await expect(list.getByRole('group')).toHaveCount(2);
  await list.getByRole('button', { name: 'Close all' }).click();
  await expect(list).toHaveCount(0);
});

test('split: drag, keys and double click do not draw the content again', async ({ page }) => {
  await openStory(page, 'core-split', 'Split pane');
  const story = page.locator('.core-ground');
  const status = story.getByRole('status');
  const side = story.getByRole('separator', { name: 'Width of the sidebar' });
  const drag = async (divider: typeof side, dx: number, dy: number) => {
    const before = (await status.textContent())!;
    const box = (await divider.boundingBox())!;
    const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
    await page.mouse.move(x, y);
    await page.mouse.down();
    await expect(divider).toHaveAttribute('data-dragging', 'true');
    await page.mouse.move(x + dx / 2, y + dy / 2);
    await page.mouse.move(x + dx, y + dy, { steps: 4 });
    // It is stored only at the end.
    await expect(status).toHaveText(before);
    await page.mouse.up();
  };
  await drag(side, 60, 0);
  await expect(status).toHaveText('Stored: sidebar 280');
  await expect(side).toHaveAttribute('aria-valuenow', '280');
  await drag(side, 400, 0);
  await expect(status).toHaveText('Stored: sidebar 420');
  await side.focus();
  await page.keyboard.press('ArrowLeft');
  await expect(status).toHaveText('Stored: sidebar 396');
  await page.keyboard.press('Home');
  await expect(status).toHaveText('Stored: sidebar 120');
  await side.dblclick();
  await expect(status).toHaveText('Stored: sidebar 200');

  const output = story.getByRole('separator', { name: 'Height of the output' });
  await drag(output, 0, -30);
  await expect(status).toHaveText('Stored: output 150');
  await output.focus();
  await page.keyboard.press('ArrowDown');
  await expect(status).toHaveText('Stored: output 126');
  for (const name of ['Sidebar', 'Content', 'Output']) {
    await expect(story.getByText(`${name}, drawn 1×`)).toBeVisible();
  }
});

test.describe('sheets on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test('footer above the keyboard, drag to close, and a half sheet', async ({ page }) => {
    await openStory(page, 'core-dialog', 'Core dialog');
    const story = page.locator('.core-ground');
    await story.getByRole('button', { name: 'Choose entries' }).tap();
    const use = page.getByRole('button', { name: 'Use 3 entries' });
    await expect(use).toBeInViewport({ ratio: 1 });
    // A window that shrinks for the keyboard, then one that is only covered by it.
    await page.setViewportSize({ width: 390, height: 500 });
    await page.getByRole('textbox', { name: 'Last entry' }).focus();
    await expect(page.getByRole('textbox', { name: 'Last entry' })).toBeInViewport({ ratio: 1 });
    await expect(use).toBeInViewport({ ratio: 1 });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.evaluate(() => {
      Object.defineProperty(visualViewport!, 'height', { value: 500, configurable: true });
      visualViewport!.dispatchEvent(new Event('resize'));
    });
    await expect.poll(async () => {
      const box = (await use.boundingBox())!;
      return box.y + box.height;
    }).toBeLessThanOrEqual(500);

    await openStory(page, 'core-sheet', 'Core sheet');
    const touch = await page.context().newCDPSession(page);
    const pull = async (title: string, by: number) => {
      const box = (await page.getByRole('heading', { name: title }).boundingBox())!;
      const at = (y: number) => [{ x: 60, y }];
      const y = box.y + 8;
      await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: at(y) });
      await page.waitForTimeout(60);
      for (const part of [0.3, 0.6, 1]) {
        await touch.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: at(y + by * part) });
        await page.waitForTimeout(40);
      }
      await page.waitForTimeout(120);
      await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    };
    const settled = () => page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running'));
    await story.getByRole('button', { name: 'From below' }).tap();
    const filter = page.getByRole('dialog', { name: 'Filter' });
    await expect(filter).toBeVisible();
    await settled();
    await pull('Filter', 50);
    await settled();
    await expect(filter).toBeVisible();
    await pull('Filter', 200);
    await expect(filter).toHaveCount(0);

    await story.getByRole('button', { name: 'Block 1' }).tap();
    const status = story.getByRole('status');
    await expect(status).toHaveText('Free above: 422');
    // The page can still be used, and Escape closes the sheet.
    await story.getByRole('radio', { name: 'Quiet' }).tap();
    await expect(page.getByRole('dialog', { name: 'Block 1' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(0);
  });
});

test('fields: names, hints and errors, fast typing, values from elsewhere', async ({ page }) => {
  await openStory(page, 'core-field', 'Core fields');
  const story = page.locator('.core-ground');
  const name = story.getByRole('textbox', { name: 'Name', exact: true });
  await expect(name).toHaveAccessibleDescription('Everyone in the scope sees it.');
  await name.fill('');
  await expect(name).toHaveAttribute('aria-invalid', 'true');
  await expect(name).toHaveAccessibleDescription(/Give the collection a name.*Everyone/);
  await page.keyboard.type('The quick brown fox jumps over the lazy dog');
  await expect(name).toHaveValue('The quick brown fox jumps over the lazy dog');
  await expect(name).not.toHaveAttribute('aria-invalid', /./);
  // Letters in the middle leave the caret where it is.
  await page.keyboard.press('Home');
  await page.keyboard.type('Oh! ');
  await expect(name).toHaveValue('Oh! The quick brown fox jumps over the lazy dog');

  const search = story.getByRole('searchbox', { name: 'Search notes' });
  for (const empty of [() => page.keyboard.press('Escape'), () => story.getByRole('button', { name: 'Clear' }).click()]) {
    await search.fill('beans');
    await empty();
    await expect(search).toHaveValue('');
  }
  // A label leads to its field.
  await story.getByText('Notes', { exact: true }).click();
  const notes = story.getByRole('textbox', { name: 'Notes', exact: true });
  await expect(notes).toBeFocused();
  const height = async () => (await notes.boundingBox())!.height;
  const before = await height();
  await notes.fill('1\n2\n3\n4\n5');
  await expect.poll(height).toBeGreaterThan(before + 40);

  const password = story.getByRole('textbox', { name: 'Password' });
  const secret = story.locator('.dxc-field', { hasText: 'Password' }).first();
  await expect(secret.locator('input')).toHaveAttribute('type', 'password');
  await secret.getByRole('button', { name: 'Show the text' }).click();
  await expect(password).toHaveAttribute('type', 'text');
  await expect(password).toHaveValue('correct horse');
  await expect(story.getByRole('textbox', { name: 'Access token' })).toHaveAttribute('autocomplete', 'off');
});

test('numbers: steps, range, text that is no number', async ({ page }) => {
  await openStory(page, 'core-field', 'Core fields');
  const story = page.locator('.core-ground');
  const state = story.getByTestId('numbers');
  const size = story.getByRole('spinbutton', { name: 'Largest file' });
  await size.focus();
  await page.keyboard.press('ArrowUp');
  await expect(size).toHaveValue('21');
  await page.keyboard.press('ArrowUp');
  await expect(size).toHaveValue('26');
  await size.fill('900');
  await expect(size).toHaveAttribute('aria-invalid', 'true');
  await expect(state).toContainText('26 MB');
  await page.keyboard.press('Tab');
  await expect(size).toHaveValue('500');
  await expect(state).toContainText('500 MB');
  await size.fill('12a');
  await page.keyboard.press('Tab');
  await expect(size).toHaveValue('12a');
  await expect(state).toContainText('500 MB');

  const ratio = story.getByRole('spinbutton', { name: 'Ratio' });
  await ratio.fill('1,');
  await page.keyboard.type('5');
  await expect(ratio).toHaveValue('1,5');
  await page.keyboard.press('Tab');
  await expect(ratio).toHaveValue('1.5');
  await ratio.fill('');
  await expect(state).toContainText('ratio none');

  const copies = story.locator('.dxc-field', { hasText: 'Copies' });
  await copies.getByRole('button', { name: 'Less' }).click();
  await copies.getByRole('button', { name: 'Less' }).click();
  await expect(copies.getByRole('button', { name: 'Less' })).toBeDisabled();
  await expect(state).toContainText('1 copies');
  await story.getByLabel('Every day at').fill('17:45');
  await expect(state).toContainText('17:45');
});

test('choices: mixed, arrows, and a change that takes time', async ({ page }) => {
  await openStory(page, 'core-choice', 'Check boxes, radio buttons, switches');
  const story = page.locator('.core-ground');
  const all = story.getByRole('checkbox', { name: 'All days' });
  await expect(all).toHaveAttribute('aria-checked', 'mixed');
  await all.focus();
  await page.keyboard.press('Space');
  await expect(story.getByRole('checkbox', { name: 'Wednesday' })).toBeChecked();
  await story.getByText('Tuesday').click();
  await expect(all).toHaveAttribute('aria-checked', 'mixed');

  const who = story.getByRole('radiogroup', { name: 'Who can see it' });
  await expect(who).toHaveAccessibleDescription('You can change it later.');
  await who.getByRole('radio', { name: 'The team' }).focus();
  await page.keyboard.press('ArrowDown');
  // The disabled option is left out.
  await expect(who.getByRole('radio', { name: 'Only me' })).toBeFocused();
  await expect(who.getByRole('radio', { name: 'Only me' })).toBeChecked();

  const slow = story.getByRole('switch', { name: 'Slow to change' });
  await slow.click();
  await expect(slow).toHaveAttribute('aria-busy', 'true');
  await expect(slow).not.toBeChecked();
  await expect(slow).toBeChecked();
});

test('slider: keys, drag and release apart', async ({ page }) => {
  await openStory(page, 'core-slider', 'Slider and progress');
  const story = page.locator('.core-ground');
  const place = story.getByTestId('place');
  const slider = story.getByRole('slider', { name: 'Position' });
  await slider.focus();
  await expect(slider).toHaveAttribute('aria-valuetext', '1:04');
  await page.keyboard.press('ArrowRight');
  await expect(place).toHaveText('At 1:05, stored 1:05');
  await page.keyboard.press('End');
  await expect(slider).toHaveAttribute('aria-valuetext', '4:00');
  await page.keyboard.press('Home');
  await expect(place).toHaveText('At 0:00, stored 0:00');

  const box = (await slider.boundingBox())!;
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + 8, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, y, { steps: 5 });
  await expect(place).toHaveText('At 2:00, stored 0:00');
  await expect(story.locator('.dxc-slider-bubble').first()).toHaveText('2:00');
  await page.mouse.up();
  await expect(place).toHaveText('At 2:00, stored 2:00');
  // The owner moves on while the thumb is held: the drag wins, and is over once it is let go.
  const skip = story.getByRole('button', { name: 'Skip to 1:00' });
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 8, y, { steps: 5 });
  await expect(place).toHaveText('At 4:00, stored 2:00');
  await skip.dispatchEvent('click');
  await expect(place).toHaveText('At 1:00, stored 2:00');
  await expect(slider).toHaveValue('240');
  await page.mouse.up();
  await expect(place).toHaveText('At 1:00, stored 4:00');
  await expect(slider).toHaveValue('60');
  // Back to where it was, for which the browser tells no change. The drag is over all the same.
  await page.keyboard.press('End');
  await expect(place).toHaveText('At 4:00, stored 4:00');
  const end = box.x + box.width - 8;
  await page.mouse.move(end, y);
  await page.mouse.down();
  await page.mouse.move(end - 60, y, { steps: 3 });
  await page.mouse.move(end, y, { steps: 3 });
  await expect(place).toHaveText('At 4:00, stored 4:00');
  await page.mouse.up();
  await page.waitForTimeout(150);
  await skip.dispatchEvent('click');
  await expect(slider).toHaveValue('60');

  // Without `on_input` the owner hears of it at the end, and the thumb moves all the same.
  const done = story.getByRole('slider', { name: 'Progress' });
  await done.focus();
  await page.keyboard.press('ArrowRight');
  await expect(done).toHaveValue('45');
  await expect(story.getByText('45 %', { exact: true })).toBeVisible();
  const volume = story.getByRole('slider', { name: 'Volume' });
  await volume.scrollIntoViewIfNeeded();
  const tall = (await volume.boundingBox())!;
  await page.mouse.click(tall.x + tall.width / 2, tall.y + 8);
  await expect(volume).toHaveValue('1');
});

test('tabs: arrows, a blocked tab, panel, fades and pages', async ({ page }) => {
  await openStory(page, 'core-tabs', 'Tabs and pages');
  const story = page.locator('.core-ground');
  const tabs = story.getByRole('tablist', { name: 'Project' });
  await tabs.getByRole('tab', { name: 'Notes' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(tabs.getByRole('tab', { name: 'Files' })).toHaveAttribute('aria-selected', 'true');
  await expect(story.getByRole('tabpanel', { name: 'Files' }).first()).toContainText('The view files');
  await page.keyboard.press('End');
  await page.keyboard.press('ArrowLeft');
  const costs = tabs.getByRole('tab', { name: 'Costs' });
  await expect(costs).toBeFocused();
  await expect(costs).toHaveAttribute('aria-selected', 'false');
  await expect(page.getByRole('tooltip')).toHaveText('Only owners see the costs.');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('tooltip')).toHaveCount(0);

  const thread = story.getByRole('tablist', { name: 'Thread' });
  await thread.getByRole('tab', { name: 'Trace' }).click();
  await expect(thread.getByText('Trace')).toBeVisible();
  await expect(thread.getByText('Changes')).toHaveCount(0);

  const links = story.getByRole('navigation', { name: 'Settings' });
  await expect(links).toHaveAttribute('data-after', 'true');
  await links.evaluate(row => row.scrollTo(9999, 0));
  await expect(links).not.toHaveAttribute('data-after', /./);
  await expect(links).toHaveAttribute('data-before', 'true');

  const pages = story.getByRole('navigation', { name: 'Pages of the log' });
  await pages.getByRole('button', { name: 'Next page' }).click();
  await expect(pages.getByRole('button', { name: 'Page 6', exact: true })).toHaveAttribute('aria-current', 'page');
  await pages.getByRole('button', { name: 'Page 1204' }).click();
  await expect(pages.getByRole('button', { name: 'Next page' })).toBeDisabled();
});

test('files: choose, drop, refuse, and the same file twice', async ({ page }) => {
  await openStory(page, 'core-files', 'Files and colours');
  const story = page.locator('.core-ground');
  const files = story.getByTestId('files');
  const table = { name: 'beds.csv', mimeType: 'text/csv', buffer: Buffer.from('a,b') };
  const input = story.getByLabel('Drop images or tables here');
  await input.setInputFiles(table);
  await expect(files).toHaveText('beds.csv');
  await input.setInputFiles(table);
  await expect(files).toHaveText('beds.csv, beds.csv');

  const drop = async (target: Locator, name: string) => {
    const data = await page.evaluateHandle(name => {
      const data = new DataTransfer();
      data.items.add(new File(['x'], name));
      return data;
    }, name);
    await target.dispatchEvent('dragover', { dataTransfer: data });
    return data;
  };
  const zone = story.locator('.dxc-drop').first();
  let data = await drop(zone, 'notes.txt');
  await expect(zone).toHaveAttribute('data-over', 'true');
  await zone.dispatchEvent('drop', { dataTransfer: data });
  await expect(story.getByText('notes.txt: only .csv, image/* are possible')).toBeVisible();
  await expect(files).toHaveText('beds.csv, beds.csv');
  // Over a list the zone shows only while something is dragged.
  const list = story.locator('.dxc-drop-area');
  // A row or a link is not for it, and goes on to what is around.
  const passed = await list.getByText('Row 2').evaluate(row => ['dragover', 'drop'].map(name => {
    const dataTransfer = new DataTransfer();
    dataTransfer.setData('text/plain', 'a task');
    let reached = false;
    document.body.addEventListener(name, () => { reached = true; }, { once: true });
    const free = row.dispatchEvent(new DragEvent(name, { dataTransfer, bubbles: true, cancelable: true }));
    return free && reached;
  }));
  expect(passed).toEqual([true, true]);
  await expect(list.getByText('Add to the list')).toHaveCount(0);
  data = await drop(list.getByText('Row 2'), 'more.csv');
  await expect(list.getByText('Add to the list')).toBeVisible();
  await list.locator('.dxc-drop-cover').dispatchEvent('drop', { dataTransfer: data });
  await expect(files).toContainText('more.csv');
  await expect(list.getByText('Add to the list')).toHaveCount(0);
});

test('colour: code, sliders and samples', async ({ page }) => {
  await openStory(page, 'core-files', 'Files and colours');
  const story = page.locator('.core-ground');
  const code = story.getByRole('textbox', { name: 'Accent' });
  await code.fill('#fa');
  await expect(code).toHaveValue('#fa');
  await page.keyboard.type('0');
  await page.keyboard.press('Tab');
  await expect(code).toHaveValue('#ffaa00');
  await story.getByRole('button', { name: 'Accent Choose a colour' }).click();
  const popover = page.getByRole('dialog', { name: 'Colour' });
  await popover.getByRole('slider', { name: 'Strength' }).fill('0');
  await expect(code).toHaveValue('#808080');
  // The hue is not lost with the colour.
  await popover.getByRole('slider', { name: 'Strength' }).fill('100');
  await expect(code).toHaveValue('#ffaa00');
  await popover.getByRole('button', { name: 'Moss' }).click();
  await expect(code).toHaveValue('#3f7d4e');
  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);
});

test('read only: no input of a field changes its value', async ({ page }) => {
  await openStory(page, 'core-files', 'Files and colours');
  const story = page.locator('.core-ground');
  const touched = story.getByTestId('touched');
  const slider = story.getByRole('slider', { name: 'Volume' });
  const box = (await slider.boundingBox())!;
  await page.mouse.click(box.x + box.width - 10, box.y + box.height / 2);
  await slider.focus();
  await page.keyboard.press('End');
  await expect(slider).toHaveValue('30');
  await expect(slider).toHaveAttribute('aria-readonly', 'true');
  // Assistive technology sets a value without a key or a pointer.
  await slider.evaluate((input: HTMLInputElement) => {
    input.value = '80';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await expect(slider).toHaveValue('30');

  await story.getByRole('button', { name: 'Tint Choose a colour' }).click({ force: true });
  await expect(page.getByRole('dialog', { name: 'Colour' })).toHaveCount(0);
  await expect(story.getByLabel('Drop a picture')).toBeDisabled();
  const copies = story.getByRole('spinbutton', { name: 'Copies' });
  await copies.focus();
  await page.keyboard.press('ArrowUp');
  await story.getByRole('switch', { name: 'Backups' }).click();
  await story.getByRole('radio', { name: 'Large' }).click();
  await expect(touched).toHaveText('Changes: 0');
});
