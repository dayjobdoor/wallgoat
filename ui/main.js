import {text} from './language.js';

const {invoke} = window.__TAURI__.core;
const {listen} = window.__TAURI__.event;
const {getCurrentWindow} = window.__TAURI__.window;

const form = document.querySelector('#form');
const sites = document.querySelector('#sites');
const template = document.querySelector('#site');
const status = document.querySelector('#status');
const pins = document.querySelector('#pins');
const loginBlocked = document.querySelector('#login-blocked');
const numbers = ['switchMinutes', 'fps', 'opacity'];
const toggles = ['enabled', 'mute', 'offOnBattery', 'checkUpdates', 'allDisplays', 'onlyFavorites'];
let isDirty = false;
let isSaving = false;
// The settings that the edits belong to. The user has seen them, or chose to replace them. They
// may hold settings of a newer version, which saving keeps.
let base = {};
// Tells the app which settings `base` was, so it does not replace others unasked.
let fingerprint = '';
// The cards of the sites in `base`, in the same order.
let baseCards = [];
// What the fields show without the edits, apart from the current site.
let filled = '';
// The unsaved edits are based on settings that something else has changed since.
let isOutdated = false;
// The user knows that closing drops the unsaved edits.
let mayClose = false;

const edited = () => {
	isDirty = true;
	mayClose = false;
	showNames();
};

const property = field => ({checkbox: 'checked', number: 'valueAsNumber'})[field.type] ?? 'value';

const addSite = (site = {}, isCurrent = false) => {
	const card = template.content.firstElementChild.cloneNode(true);
	card.site = site;
	for (const field of card.querySelectorAll('[data-key]')) {
		const value = site[field.dataset.key];
		if (value !== undefined) {
			field[property(field)] = value;
			// The field cannot show it: a mistake in the file, or a choice of a newer version.
			field.isUnshown = value !== '' && field.value === '';
			field.addEventListener('input', () => {
				field.isUnshown = false;
			});
		}
	}

	card.querySelector('[name=current]').checked = isCurrent;
	const only = card.querySelector('[data-key=only]');
	const checkOnly = () => {
		try {
			document.createDocumentFragment().querySelector(only.value || '*');
			only.setCustomValidity('');
		} catch {
			only.setCustomValidity(text('This is not a CSS selector', 'CSS セレクターとして正しくありません'));
			only.closest('details').open = true;
		}
	};
	only.addEventListener('input', checkOnly);
	checkOnly();
	card.querySelector('.remove').addEventListener('click', () => {
		const next = card.nextElementSibling ?? card.previousElementSibling;
		card.remove();
		// Otherwise the keyboard starts again at the top.
		(next?.querySelector('.remove') ?? document.querySelector('#add')).focus();
		edited();
	});
	sites.append(card);
	return card;
};

// Each select remembers the card of its site, so the choice survives edits to the list.
const showNames = () => {
	const cards = [...sites.children];
	const names = cards.map(card => card.querySelector('[data-key=title]').value || card.querySelector('[data-key=url]').value || text('New site', '新しいサイト'));
	for (const [index, card] of cards.entries()) {
		// The fields of all sites have the same labels. A screen reader adds the name of the group.
		card.ariaLabel = names[index];
	}

	for (const select of pins.querySelectorAll('select')) {
		select.replaceChildren(new Option(text('No site of its own', '固定しない')), ...names.map(name => new Option(name)));
		select.selectedIndex = cards.indexOf(select.card) + 1;
	}
};

const addPin = (display, card) => {
	const label = document.createElement('label');
	const select = document.createElement('select');
	select.dataset.display = display;
	select.card = card;
	select.addEventListener('input', () => {
		select.card = sites.children[select.selectedIndex - 1];
	});
	label.append(text(`Always on ${display} `, `${display} に固定するサイト `), select);
	pins.append(label);
};

const showOpacity = () => {
	document.querySelector('#opacity-value').value = `${form.elements.opacity.value}%`;
};

// The fingerprint stands for the config, apart from the current site.
const stateKey = ({config, ...rest}) => JSON.stringify(rest);

const show = state => {
	const {config, displays, autostart} = state;
	base = config;
	fingerprint = state.fingerprint;
	filled = stateKey(state);
	isOutdated = false;
	sites.replaceChildren();
	baseCards = config.sites.map((site, index) => addSite(site, index === config.current));
	for (const key of toggles) {
		form.elements[key].checked = config[key];
	}

	form.elements.autostart.checked = autostart;
	for (const key of numbers) {
		form.elements[key].value = config[key];
	}

	showOpacity();

	// Keep a display that is unplugged now, so saving does not forget it.
	const names = new Set([...displays, ...Object.keys(config.pinned), ...(config.mainDisplay ? [config.mainDisplay] : [])]);
	form.elements.mainDisplay.replaceChildren(new Option(text('Primary display', 'システムの主画面'), ''), ...[...names].map(name => new Option(name)));
	form.elements.mainDisplay.value = config.mainDisplay ?? '';
	pins.replaceChildren();
	if (names.size > 1 || Object.keys(config.pinned).length > 0) {
		for (const name of names) {
			addPin(name, sites.children[config.pinned[name]]);
		}
	}

	showNames();
	isDirty = false;
};

const currentField = card => card?.querySelector('[name=current]');

// Never drops unsaved edits, or the place of the keyboard when only the site has changed.
const refresh = async () => {
	const state = await invoke('get_state');
	loginBlocked.hidden = !state.autostartBlocked;
	if (!isDirty && stateKey(state) !== filled) {
		show(state);
		return;
	}

	const {config} = state;
	isOutdated ||= state.fingerprint !== fingerprint;
	if (!isOutdated) {
		// Saving an edit must not switch back, unless the user chose another site here.
		if (currentField(baseCards[base.current])?.checked && baseCards[config.current]) {
			currentField(baseCards[config.current]).checked = true;
		}

		base = config;
	}
};

const read = () => {
	const cards = [...sites.children];
	const config = {
		...base,
		sites: cards.map(card => ({
			...card.site,
			...Object.fromEntries([...card.querySelectorAll('[data-key]')]
				.filter(field => field.value || !field.isUnshown)
				.map(field => [field.dataset.key, field[property(field)]])),
		})),
		current: Math.max(0, cards.findIndex(card => currentField(card).checked)),
		mainDisplay: form.elements.mainDisplay.value || null,
		pinned: Object.fromEntries([...pins.querySelectorAll('select')]
			.map(select => [select.dataset.display, cards.indexOf(select.card)])
			.filter(([, index]) => index >= 0)),
	};
	for (const key of numbers) {
		config[key] = form.elements[key].valueAsNumber;
	}

	for (const key of toggles) {
		config[key] = form.elements[key].checked;
	}

	return config;
};

form.addEventListener('input', ({target}) => {
	// Choosing a file changes nothing by itself.
	if (target.id === 'import') {
		return;
	}

	edited();
	showOpacity();
	status.value = '';
});

document.querySelector('#add').addEventListener('click', () => {
	addSite({}, sites.children.length === 0).querySelector('[data-key=url]').focus();
	edited();
});

const isWebsite = url => /^https?:\/\//i.test(url);

document.querySelector('#export').addEventListener('click', async () => {
	// Local files differ between computers.
	const all = read().sites;
	const shared = all.filter(({url}) => isWebsite(url));
	const left = all.length - shared.length;
	try {
		const path = await invoke('export_settings', {text: JSON.stringify({sites: shared}, undefined, 2)});
		status.value = text(`Exported to ${path}`, `${path} に書き出しました`) + (left > 0 ? text(
			`. Left out: ${left}, because only addresses with https:// or http:// work elsewhere`,
			`。${left} 件は除きました。ほかで使えるのは https:// か http:// のアドレスだけです`,
		) : '');
	} catch (error) {
		status.value = String(error);
	}
});

// A page says `https://a.test/` where the user wrote `https://a.test`. What is not a URL yet, like
// an empty field or a path, stays as it is.
const comparable = url => {
	try {
		return new URL(url).href;
	} catch {
		return url;
	}
};

document.querySelector('#import').addEventListener('change', async ({target}) => {
	try {
		const config = JSON.parse(await target.files[0].text());
		// Before the first one is added: a file that is refused must not leave half of its sites.
		if (!config.sites.every(site => typeof site?.url === 'string')) {
			throw new TypeError('Not a list of sites');
		}

		// The JavaScript of a local site reads its whole folder, and here somebody else may have
		// written both. An export has no local files anyway.
		const websites = config.sites.filter(({url}) => isWebsite(url));
		const refused = config.sites.length - websites.length;
		const note = refused > 0 ? text(
			` Left out: ${refused}, because only addresses with https:// or http:// can be imported.`,
			`${refused} 件は除きました。取り込めるのは https:// か http:// のアドレスだけです。`,
		) : '';
		const known = new Set(read().sites.map(({url}) => comparable(url)));
		const added = websites.filter(({url}) => {
			const isNew = !known.has(comparable(url));
			known.add(comparable(url));
			return isNew;
		});
		for (const site of added) {
			addSite(site, sites.children.length === 0);
		}

		if (added.length > 0) {
			edited();
			status.value = text(
				`New sites: ${added.length}.${note} Check their JavaScript, then save`,
				`新しいサイト: ${added.length} 件。${note}JavaScript を確認してから保存してください`,
			);
		} else {
			status.value = note
				? text(`No new sites.${note}`, `新しいサイトはありません。${note}`)
				: text('All sites of this file are in the list already', 'このファイルのサイトは、すべて一覧にあります');
		}
	} catch {
		status.value = text('This file is not an export of Wallgoat', 'Wallgoat が書き出したファイルではありません');
	}

	target.value = '';
});

// A link on a website asked for this, or the user while browsing. Only saving adds it.
const suggest = async () => {
	const url = await invoke('take_suggested');
	if (!url) {
		return;
	}

	const known = [...sites.children].find(card => comparable(card.querySelector('[data-key=url]').value) === comparable(url));
	if (known) {
		known.scrollIntoView();
		status.value = text(`${url} is in the list already`, `${url} はすでに一覧にあります`);
		return;
	}

	addSite({url}, sites.children.length === 0).scrollIntoView();
	edited();
	status.value = text(`Save to add ${url}`, `保存すると ${url} が加わります`);
};

const savedMessage = ({sites}) => {
	const triggers = [...sites.map(site => site.startsAt), ...sites.map(site => site.look)].filter(trigger => trigger && trigger !== 'none');
	const twice = triggers.find((trigger, index) => triggers.indexOf(trigger) !== index);
	if (!twice) {
		return text('Saved', '保存しました');
	}

	const look = template.content.querySelector(`[data-key=look] [value="${CSS.escape(twice)}"]`);
	const name = look?.text ?? twice;
	return text(
		`Saved, but of the sites that switch at “${name}” only one can show`,
		`保存しました。ただし「${name}」に切り替わるサイトが複数あり、表示されるのは 1 つだけです`,
	);
};

// A browser cannot show a mistake inside a closed part, so saving would do nothing without a word.
// Only for the first one, where the browser goes too.
form.addEventListener('invalid', ({target}) => {
	const details = target.closest('details:not([open])');
	if (details && target === form.querySelector(':is(input, select, textarea):invalid')) {
		details.open = true;
		setTimeout(() => target.reportValidity());
	}
}, true);

const askToReplace = async () => {
	const state = await invoke('get_state');
	base = state.config;
	fingerprint = state.fingerprint;
	// No card in the form belongs to those sites.
	baseCards = [];
	isOutdated = false;
	mayClose = true;
	status.value = text(
		'Something else changed the settings. Save again to replace that, or close this window to keep it',
		'設定がほかの操作で変わりました。もう一度保存すると上書きし、このウインドウを閉じると変更後の設定を残します',
	);
};

form.addEventListener('submit', async event => {
	event.preventDefault();
	// A second save now would see the old settings and ask again.
	if (isSaving) {
		return;
	}

	if (isOutdated) {
		await askToReplace();
		return;
	}

	// Cleared before the call, so an edit made while it runs still counts as unsaved.
	isDirty = false;
	isSaving = true;
	status.value = '';
	const config = read();
	const cards = [...sites.children];
	let result;
	let message;
	try {
		result = await invoke('save_config', {config, baseFingerprint: fingerprint, autostart: form.elements.autostart.checked});
	} catch (error) {
		message = String(error);
	}

	isSaving = false;
	if (result) {
		message = result.problem ?? savedMessage(config);
		base = result.config;
		fingerprint = result.fingerprint;
		baseCards = cards;
		// The app may have corrected something, so the fields are filled again. Edits made while
		// the save ran stay.
		filled = '';
	} else {
		isDirty = true;
		if (!message) {
			await askToReplace();
			return;
		}
	}

	// It did not run for the changes that came during the save. The cards it makes are new, but for
	// the user they are the same: the keyboard and the open parts stay.
	const fields = () => [...form.querySelectorAll('input, select, textarea, summary, button')];
	const before = fields();
	const place = before.indexOf(document.activeElement);
	const opened = before.map(field => field.matches('details[open] > summary'));
	await refresh();
	const after = fields();
	if (after.length === before.length) {
		for (const [index, field] of after.entries()) {
			if (opened[index]) {
				field.parentElement.open = true;
			}
		}

		after[place]?.focus({preventScroll: true});
	}

	status.value = message;
});

// The tray and the command line change the config too.
await listen('wallgoat-changed', async () => {
	if (!isSaving) {
		await refresh();
	}
});
loginBlocked.querySelector('button').addEventListener('click', () => invoke('open_login_settings'));
// The user may come back from the system settings, which tell nobody about a change.
window.addEventListener('focus', async () => {
	if (!isSaving) {
		await refresh();
	}
});
await listen('wallgoat-message', ({payload}) => {
	status.value = payload;
});
await refresh();
form.inert = false;
await listen('wallgoat-suggested', suggest);
await suggest();
await getCurrentWindow().onCloseRequested(event => {
	if (isDirty && !mayClose) {
		event.preventDefault();
		mayClose = true;
		status.value = text(
			'Not saved yet. Save, or close again to drop the changes',
			'まだ保存していません。保存するか、もう一度閉じると変更を破棄します',
		);
	}
});
