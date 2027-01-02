import {expect, test} from '@playwright/test';
import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';

// The Rust tests keep this file equal to what the app sends.
const defaults = JSON.parse(readFileSync(new URL('config.json', import.meta.url)));
const [site] = defaults.sites;

// Opens the settings with this config. The page gets a stand-in for the app behind it.
const open = async (page, config, {lang = 'en', suggested} = {}) => {
	await page.route('http://settings.test/*', route => route.fulfill({
		path: fileURLToPath(new URL(`../ui${new URL(route.request().url()).pathname}`, import.meta.url)),
	}));
	await page.addInitScript(({initial, suggested}) => {
		const listeners = {};
		const app = {
			config: initial,
			suggested,
			saves: 0,
			autostart: false,
			autostartBlocked: false,
			change(changes) {
				Object.assign(app.config, changes);
				return listeners['wallgoat-changed']();
			},
			suggest(url) {
				app.suggested = url;
				return listeners['wallgoat-suggested']();
			},
			// As in Tauri: the window goes unless the page refuses.
			async close() {
				let stays = false;
				await app.onClose({preventDefault() {
					stays = true;
				}});
				return !stays;
			},
			fail(message) {
				listeners['wallgoat-message']({payload: message});
			},
		};
		const fingerprint = () => JSON.stringify({...app.config, current: 0});
		const commands = {
			get_state: () => structuredClone({config: app.config, fingerprint: fingerprint(), displays: ['Built-in'], autostart: app.autostart, autostartBlocked: app.autostartBlocked}),
			open_login_settings() {
				app.loginSettings = true;
			},
			// As in the app, the others hear of the change before the save returns.
			async save_config({config, baseFingerprint, autostart}) {
				app.saves++;
				await app.disk;
				if (app.refusal) {
					throw app.refusal;
				}

				if (baseFingerprint !== fingerprint()) {
					return null;
				}

				app.config = config;
				app.autostart = autostart;
				listeners['wallgoat-changed']();
				return structuredClone({config, fingerprint: fingerprint(), problem: app.problem ?? null});
			},
			export_settings({text}) {
				app.exported = JSON.parse(text);
				return 'file.json';
			},
			take_suggested() {
				const url = app.suggested ?? null;
				app.suggested = null;
				return url;
			},
		};
		window.app = app;
		window.__TAURI__ = {
			core: {invoke: async (name, input) => commands[name](input)},
			window: {
				getCurrentWindow: () => ({
					async onCloseRequested(listener) {
						app.onClose = listener;
					},
				}),
			},
			event: {
				async listen(name, listener) {
					listeners[name] = listener;
				},
			},
		};
	}, {initial: {...defaults, ...config}, suggested});
	await page.goto(`http://settings.test/index.html?lang=${lang}`);
	await expect(page.locator('[data-key=title]').first()).toHaveValue('A');
};

const save = page => page.getByRole('button', {name: 'Save'}).click();
const status = page => page.locator('#status');

test('every choice in the window is saved', async ({page}) => {
	await open(page, {
		enabled: true, mute: true, offOnBattery: false, checkUpdates: false, allDisplays: false, onlyFavorites: false,
		switchMinutes: 0, fps: 0, opacity: 100, mainDisplay: null, pinned: {TV: 0},
	});
	await page.getByRole('button', {name: 'Add site'}).click();
	const added = page.getByLabel('URL').last();
	await expect(added).toBeFocused();
	await added.fill('https://b.test');
	await page.getByLabel('Title').last().fill('B');
	await page.getByLabel('Favorite.').last().check();
	await page.getByLabel('Invert colors').last().check();
	await page.getByLabel('Stop animations').last().check();
	await page.getByLabel('Reload every').last().fill('5');
	await page.getByLabel('Switch to it at').last().fill('07:30');
	await page.getByLabel('Switch to it when').last().selectOption('dark');
	await page.locator('summary').last().click();
	await page.getByLabel('Show only the element').last().fill('#a');
	await page.getByRole('textbox', {name: 'CSS', exact: true}).last().fill('b {}');
	await page.getByRole('textbox', {name: 'JavaScript', exact: true}).last().fill('c()');
	await page.getByLabel('use only favorites').check();
	await page.getByLabel('Show wallpaper').uncheck();
	await page.getByLabel('Mute audio').uncheck();
	await page.getByLabel('Turn off while on battery').check();
	await page.getByLabel('Start at login').check();
	await page.getByLabel('Look for a new version').check();
	await page.getByLabel('Show on all displays').check();
	await page.getByLabel('Next site every').fill('15');
	await page.getByLabel('Limit animations').fill('30');
	await page.getByLabel('Opacity').fill('50');
	await page.getByLabel('Main display').selectOption('Built-in');
	await page.getByLabel('Always on Built-in').selectOption('B');
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.autostart)).toBe(true);
	expect(await page.evaluate(() => app.config)).toMatchObject({
		enabled: false, mute: false, offOnBattery: true, checkUpdates: true, allDisplays: true, onlyFavorites: true,
		switchMinutes: 15, fps: 30, opacity: 50, mainDisplay: 'Built-in', pinned: {TV: 0, 'Built-in': 1},
		sites: [{url: 'https://a.test', favorite: false}, {
			url: 'https://b.test', title: 'B', favorite: true, invert: true, still: true, reloadMinutes: 5,
			startsAt: '07:30', look: 'dark', only: '#a', css: 'b {}', js: 'c()',
		}],
	});
});

test('nothing in the Japanese window is left in English', async ({page}) => {
	await open(page, {pinned: {TV: 0}}, {lang: 'ja'});
	const english = await page.evaluate(() => {
		const walker = document.createTreeWalker(document, NodeFilter.SHOW_TEXT);
		const left = [];
		while (walker.nextNode()) {
			const text = walker.currentNode.data.trim();
			if (/[a-z]/i.test(text) && !/[ぁ-んァ-ヶ一-龠]/.test(text)) {
				left.push(text);
			}
		}

		return left;
	});
	// Names, and the site and the displays of this test.
	expect(new Set(english)).toEqual(new Set(['A', 'TV', 'Built-in', 'CSS', 'JavaScript']));
	await expect(page).toHaveTitle('Wallgoat の設定');
	await expect(page.locator('html')).toHaveAttribute('lang', 'ja');

	await page.getByRole('button', {name: 'サイトを追加'}).click();
	await page.getByLabel('URL').last().fill('https://b.test');
	await page.getByRole('button', {name: '保存'}).click();
	await expect(status(page)).toHaveText('保存しました');
	expect(await page.evaluate(() => app.config.sites.length)).toBe(2);
});

test('saving asks before it replaces a change from elsewhere', async ({page}) => {
	await open(page);
	await page.getByLabel('Title').fill('Mine');
	await page.evaluate(site => app.change({sites: [...app.config.sites, {...site, url: 'https://b.test'}]}), site);
	await save(page);
	await expect(status(page)).toContainText('Save again to replace');
	expect(await page.evaluate(() => app.saves)).toBe(0);

	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config.sites.map(({title}) => title))).toEqual(['Mine']);
});

test('a switch of the site leaves the keyboard and the open parts alone', async ({page}) => {
	await open(page, {sites: [site, {...site, url: 'https://b.test', title: 'B'}]});
	await page.locator('summary').first().click();
	const css = page.getByLabel('CSS', {exact: true}).first();
	await css.focus();
	await page.evaluate(() => app.change({current: 1}));
	await expect(page.getByRole('group', {name: 'B'}).getByLabel('Show this site')).toBeChecked();
	await expect(css).toBeFocused();

	await page.evaluate(() => app.change({opacity: 50}));
	await expect(page.getByLabel('Opacity')).toHaveValue('50');
});

test('saving leaves the keyboard and the open parts alone', async ({page}) => {
	await open(page, {sites: [site, {...site, url: 'https://b.test', title: 'B'}]});
	await page.locator('summary').last().click();
	const title = page.getByLabel('Title').last();
	await title.fill('C');
	await title.press('Enter');
	await expect(status(page)).toHaveText('Saved');
	await expect(title).toBeFocused();
	await expect(title).toHaveValue('C');
	await expect(page.getByLabel('JavaScript').last()).toBeVisible();
	await expect(page.getByLabel('JavaScript').first()).toBeHidden();
});

test('saving an edit does not switch back to an earlier site', async ({page}) => {
	await open(page, {sites: [site, {...site, url: 'https://b.test', title: 'B'}, {...site, url: 'https://c.test', title: 'C'}]});
	await page.getByLabel('Title').first().fill('Mine');
	await page.evaluate(() => app.change({current: 1}));
	await expect(page.getByRole('group', {name: 'B'}).getByLabel('Show this site')).toBeChecked();
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config.current)).toBe(1);

	await page.getByRole('group', {name: 'C'}).getByLabel('Show this site').check();
	await page.evaluate(() => app.change({current: 0}));
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config.current)).toBe(2);
});

test('an edit made while a save runs is kept for the next one', async ({page}) => {
	await open(page);
	await page.evaluate(() => {
		app.disk = new Promise(resolve => {
			app.finish = resolve;
		});
	});
	await page.getByLabel('Title').fill('First');
	await save(page);
	await page.getByLabel('Title').fill('Second');
	await page.evaluate(() => app.finish());
	await expect(status(page)).toHaveText('Saved');
	await expect(page.getByLabel('Title')).toHaveValue('Second');

	await save(page);
	await expect.poll(() => page.evaluate(() => app.config.sites[0].title)).toBe('Second');
});

const slowSave = async page => {
	await page.evaluate(() => {
		app.disk = new Promise(resolve => {
			app.finish = resolve;
		});
	});
	await page.getByLabel('Title').fill('Mine');
	await save(page);
};

test('a second click while a save runs does nothing', async ({page}) => {
	await open(page);
	await slowSave(page);
	await save(page);
	await page.evaluate(() => app.finish());
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.saves)).toBe(1);
});

test('saving asks before it replaces a change that came while it ran', async ({page}) => {
	await open(page, {enabled: true});
	await slowSave(page);
	await page.evaluate(() => {
		app.change({enabled: false});
		app.finish();
	});
	await expect(status(page)).toContainText('Save again to replace');
	expect(await page.evaluate(() => app.config)).toMatchObject({enabled: false, sites: [{title: 'A'}]});
	await expect(page.getByLabel('Title')).toHaveValue('Mine');

	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config)).toMatchObject({enabled: true, sites: [{title: 'Mine'}]});
});

test('a refused save does not hide a change that came while it ran', async ({page}) => {
	await open(page, {enabled: true});
	await slowSave(page);
	await page.evaluate(() => {
		app.refusal = 'no such file';
		app.change({enabled: false});
		app.finish();
	});
	await expect(status(page)).toHaveText('no such file');

	await page.evaluate(() => {
		app.refusal = undefined;
	});
	await save(page);
	await expect(status(page)).toContainText('Save again to replace');
	expect(await page.evaluate(() => app.config.enabled)).toBe(false);
});

test('a problem after saving shows, and leaves nothing to save', async ({page}) => {
	await open(page);
	await page.evaluate(() => {
		app.problem = 'cannot show it';
	});
	await page.getByLabel('Title').fill('Mine');
	await save(page);
	await expect(status(page)).toHaveText('cannot show it');
	expect(await page.evaluate(() => app.config.sites[0].title)).toBe('Mine');
	expect(await page.evaluate(() => app.close())).toBe(true);
});

test('a refused save keeps the edits', async ({page}) => {
	await open(page);
	await page.evaluate(() => {
		app.refusal = 'invalid URL';
	});
	await page.getByLabel('Title').fill('Mine');
	await save(page);
	await expect(status(page)).toHaveText('invalid URL');
	// A change of the current site alone would not fill the fields again.
	await page.evaluate(() => app.change({opacity: 50}));
	await expect(page.getByLabel('Title')).toHaveValue('Mine');
});

test('a CSS selector with a mistake is not saved', async ({page}) => {
	await open(page);
	await page.getByText('Part of the page').click();
	const selector = page.getByLabel('Show only the element');
	await selector.fill('#');
	await save(page);
	await expect(selector).toHaveJSProperty('validationMessage', 'This is not a CSS selector');
	expect(await page.evaluate(() => app.saves)).toBe(0);

	await selector.fill('#chart');
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config.sites[0].only)).toBe('#chart');
});

test('a problem with the wallpaper shows in the window', async ({page}) => {
	await open(page);
	await page.evaluate(() => app.fail('cannot open the page'));
	await expect(status(page)).toHaveText('cannot open the page');
});

test('a site from a link is added only by saving', async ({page}) => {
	await open(page);
	await page.evaluate(() => app.suggest('https://new.test'));
	await expect(page.getByLabel('URL').last()).toHaveValue('https://new.test');
	await expect(status(page)).toContainText('https://new.test');
	expect(await page.evaluate(() => app.config.sites.length)).toBe(1);

	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config.sites.map(({url}) => url))).toEqual(['https://a.test', 'https://new.test']);
});

test('a site suggested before the window was open is added to the others', async ({page}) => {
	await open(page, {}, {suggested: 'https://new.test'});
	await expect(status(page)).toContainText('Save to add https://new.test');
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config.sites.map(({url}) => url))).toEqual(['https://a.test', 'https://new.test']);
});

test('a suggested site keeps the edits that are not saved, finished or not', async ({page}) => {
	await open(page);
	await page.getByLabel('Title').fill('Mine');
	await page.getByRole('button', {name: 'Add site'}).click();
	await page.getByRole('button', {name: 'Add site'}).click();
	await page.getByLabel('URL').last().fill('~/page.html');
	await page.evaluate(() => app.suggest('https://new.test/'));
	await expect(status(page)).toContainText('Save to add https://new.test/');
	const values = key => page.locator(`[data-key=${key}]`).evaluateAll(fields => fields.map(({value}) => value));
	expect(await values('url')).toEqual(['https://a.test', '', '~/page.html', 'https://new.test/']);
	expect(await values('title')).toEqual(['Mine', '', '', '']);
});

test('a suggested site that is in the list is not added twice', async ({page}) => {
	await open(page);
	// As the browser writes it.
	await page.evaluate(() => app.suggest('https://a.test/'));
	await expect(status(page)).toContainText('in the list already');
	await expect(page.getByLabel('Title')).toHaveCount(1);
	expect(await page.evaluate(() => app.close()), 'there is nothing to save').toBe(true);
});

test('a file with a broken site adds nothing', async ({page}) => {
	await open(page);
	await page.getByLabel('Import').setInputFiles({
		name: 'broken.json',
		mimeType: 'application/json',
		buffer: Buffer.from(JSON.stringify({sites: [{...site, url: 'https://new.test'}, 'broken']})),
	});
	await expect(status(page)).toContainText('not an export');
	await expect(page.getByLabel('Title')).toHaveCount(1);
	expect(await page.evaluate(() => app.close()), 'there is nothing to save').toBe(true);
});

test('a file without new sites changes nothing', async ({page}) => {
	await open(page);
	await page.getByLabel('Import').setInputFiles({
		name: 'wallgoat.json',
		mimeType: 'application/json',
		buffer: Buffer.from(JSON.stringify({sites: [site]})),
	});
	await expect(status(page)).toContainText('in the list already');
	expect(await page.evaluate(() => app.close()), 'there is nothing to save').toBe(true);
});

test('a file cannot bring local files into the list', async ({page}) => {
	await open(page);
	const load = urls => page.getByLabel('Import').setInputFiles({
		name: 'wallgoat.json',
		mimeType: 'application/json',
		buffer: Buffer.from(JSON.stringify({sites: urls.map(url => ({...site, url}))})),
	});
	const local = ['~/.bashrc', ' ~/.bashrc', '"/etc/hosts"', 'file:///etc/hosts', 'C:/a.html', String.raw`\\server\a.html`];
	await load(local);
	await expect(status(page)).toContainText(`No new sites. Left out: ${local.length}`);
	expect(await page.evaluate(() => app.close()), 'there is nothing to save').toBe(true);

	await load([...local, 'HTTPS://new.test', 'https://new.test/']);
	await expect(status(page)).toContainText(`New sites: 1. Left out: ${local.length}`);
	await expect(page.getByLabel('Title')).toHaveCount(2);
});

test('a time with a mistake can be removed', async ({page}) => {
	await open(page, {sites: [{...site, startsAt: '25:00'}]});
	const time = page.getByLabel('Switch to it at');
	await time.fill('07:30');
	await time.blur();
	await time.focus();
	// Hour, minute and AM or PM. WebKit refuses to save a time that a script has emptied.
	await page.keyboard.press('Backspace');
	await page.keyboard.press('ArrowRight');
	await page.keyboard.press('Backspace');
	await page.keyboard.press('ArrowRight');
	await page.keyboard.press('Backspace');
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config.sites[0].startsAt)).toBe('');
});

test('saving keeps what the window does not show', async ({page}) => {
	await open(page, {zoom: 2, sites: [{...site, tags: ['x'], look: 'sepia', startsAt: 'sunset'}]});
	await page.getByLabel('Title').fill('Mine');
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config)).toMatchObject({zoom: 2, sites: [{title: 'Mine', tags: ['x'], look: 'sepia', startsAt: 'sunset'}]});
});

test('the only display shows its own site and keeps it', async ({page}) => {
	await open(page, {pinned: {'Built-in': 0}});
	await expect(page.getByLabel('Always on Built-in')).toHaveValue('A');
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config.pinned)).toEqual({'Built-in': 0});
});

test('a display keeps its site when another one is removed', async ({page}) => {
	await open(page, {sites: [site, {...site, url: 'https://b.test', title: 'B'}], pinned: {'Built-in': 1}});
	const pin = page.getByLabel('Always on Built-in');
	await expect(pin).toHaveValue('B');
	await page.getByRole('group', {name: 'A'}).getByRole('button', {name: 'Remove'}).click();
	await expect(pin).toHaveValue('B');
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config.pinned)).toEqual({'Built-in': 0});

	await page.getByRole('button', {name: 'Remove'}).click();
	await save(page);
	await expect.poll(() => page.evaluate(() => app.config.pinned)).toEqual({});
});

test('saving keeps the choices for a display that is unplugged', async ({page}) => {
	await open(page, {mainDisplay: 'Desk', pinned: {TV: 0}});
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await page.evaluate(() => app.config)).toMatchObject({mainDisplay: 'Desk', pinned: {TV: 0}});
});

test('sites move to another computer without the other settings', async ({page}) => {
	await open(page, {opacity: 50, sites: [site, {...site, url: 'file:///a.html'}, {...site, url: 'C:/a.html'}]});
	await page.getByRole('button', {name: 'Export'}).click();
	await expect(status(page)).toContainText('Exported');
	await expect(status(page)).toContainText('Left out: 2');
	expect(await page.evaluate(() => app.exported)).toEqual({sites: [site]});

	await page.getByLabel('Import').setInputFiles({
		name: 'wallgoat.json',
		mimeType: 'application/json',
		buffer: Buffer.from(JSON.stringify({opacity: 20, mute: false, sites: [site, {...site, url: 'https://new.test'}]})),
	});
	await expect(status(page)).toContainText('New sites: 1.');
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	const {opacity, mute, sites} = await page.evaluate(() => app.config);
	expect({opacity, mute, urls: sites.map(({url}) => url)}).toEqual({
		opacity: 50, mute: true, urls: ['https://a.test', 'file:///a.html', 'C:/a.html', 'https://new.test'],
	});
});

test('saving warns about two sites that switch at the same time', async ({page}) => {
	await open(page, {sites: [{...site, startsAt: '07:30'}, {...site, url: 'https://b.test', startsAt: '07:30'}]});
	await save(page);
	await expect(status(page)).toContainText('07:30');

	// A time that nobody can read stays in the file until the user corrects it.
	const unreadable = await page.context().newPage();
	await open(unreadable, {sites: [{...site, startsAt: '7"30'}, {...site, url: 'https://b.test', startsAt: '7"30'}]});
	await save(unreadable);
	await expect(status(unreadable)).toContainText('7"30');
});

test('saving warns about two sites that follow the same look, by the name in the window', async ({page}) => {
	await open(page, {sites: [{...site, look: 'dark'}, {...site, url: 'https://b.test', look: 'dark'}]}, {lang: 'ja'});
	await page.getByRole('button', {name: '保存'}).click();
	await expect(status(page)).toContainText('「ダーク」');
});

test('a mistake in a closed part is shown on saving', async ({page}) => {
	await open(page, {sites: [{...site, only: '###'}]});
	const only = page.getByLabel('Show only the element');
	await expect(only).toBeVisible();
	await page.locator('summary').click();
	await expect(only).toBeHidden();
	await save(page);
	await expect(only).toBeFocused();
	expect(await page.evaluate(() => app.saves)).toBe(0);
});

test('of two mistakes the first one is shown', async ({page}) => {
	await open(page, {sites: [site, {...site, url: 'https://b.test', only: '###'}]});
	await page.locator('summary').last().click();
	const url = page.getByLabel('URL').first();
	await url.fill('');
	await save(page);
	await expect(url).toBeFocused();
	// A later mistake would take the focus with a timer.
	await page.evaluate(() => new Promise(resolve => {
		setTimeout(resolve, 50);
	}));
	await expect(url).toBeFocused();
});

test('the keyboard stays in place when a site is removed', async ({page}) => {
	await open(page, {sites: [site, {...site, url: 'https://b.test', title: 'B'}]});
	const remove = page.getByRole('button', {name: 'Remove'});
	await remove.first().press('Enter');
	await expect(remove).toBeFocused();
	await remove.press('Enter');
	await expect(page.getByRole('button', {name: 'Add site'})).toBeFocused();
});

test('the footer never covers the focused field', async ({page, browserName}) => {
	await page.setViewportSize({width: 640, height: 400});
	await open(page);
	const last = page.getByLabel('Show wallpaper');
	// The focused field while the footer covers it.
	const covered = () => page.evaluate(() => {
		const {bottom} = document.activeElement.getBoundingClientRect();
		const isCovered = bottom > document.querySelector('footer').getBoundingClientRect().top;
		return isCovered ? document.activeElement.outerHTML : '';
	});
	await page.getByLabel('URL').first().focus();
	// More steps than there are fields, or a field that cannot be reached would end in a timeout.
	for (let step = 0; step < 40 && !await last.evaluate(field => field === document.activeElement); step++) {
		await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
		// WebKit may scroll a moment after the focus.
		await expect.poll(covered, {intervals: [20]}).toBe('');
	}

	await expect(last).toBeFocused();
});

test('a start at login that the system blocks leads to its settings', async ({page}) => {
	await open(page);
	const button = page.getByRole('button', {name: 'Open System Settings'});
	await expect(button).toBeHidden();
	const comeBack = isBlocked => page.evaluate(isBlocked => {
		Object.assign(app, {autostart: true, autostartBlocked: isBlocked});
		window.dispatchEvent(new Event('focus'));
	}, isBlocked);

	await page.getByLabel('Title').fill('Mine');
	await comeBack(true);
	await button.click();
	expect(await page.evaluate(() => app.loginSettings)).toBe(true);
	await comeBack(false);
	await expect(button).toBeHidden();
	await expect(page.getByLabel('Title'), 'the edit stays').toHaveValue('Mine');
});

test('closing asks once before it drops edits', async ({page}) => {
	await open(page);
	const close = () => page.evaluate(() => app.close());
	expect(await close()).toBe(true);
	await page.getByLabel('Title').fill('Mine');
	expect(await close()).toBe(false);
	await expect(status(page)).toContainText('close again');
	expect(await close()).toBe(true);

	await page.getByLabel('Title').fill('More');
	expect(await close(), 'after another edit').toBe(false);
	await save(page);
	await expect(status(page)).toHaveText('Saved');
	expect(await close(), 'saved').toBe(true);
});
