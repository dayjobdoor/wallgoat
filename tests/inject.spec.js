import {readFileSync} from 'node:fs';
import {expect, test} from '@playwright/test';

const script = readFileSync(new URL('../src-tauri/src/inject.js', import.meta.url), 'utf8').trimEnd();
// A test in engine.rs checks that the app sends exactly these.
const defaults = JSON.parse(readFileSync(new URL('options.json', import.meta.url), 'utf8'));
const image = JSON.parse(readFileSync(new URL('image.json', import.meta.url), 'utf8'));

// Loads `html` as a site with these options. `before` runs first in the page, like the browser.
const open = async (page, html, options, before) => {
	if (before) {
		await page.addInitScript(before);
	}

	await page.addInitScript(`${script}(${JSON.stringify({...defaults, ...options})});`);
	await page.route('http://site.test/', route => route.fulfill({contentType: 'text/html', body: `<!doctype html>${html}`}));
	await page.goto('http://site.test/');
};

// One second of silence. Every engine plays WAV, which is not true for video formats.
const silence = () => {
	const wav = Buffer.alloc(44 + 8000, 128);
	wav.write('RIFF', 0);
	wav.writeUInt32LE(36 + 8000, 4);
	wav.write('WAVEfmt ', 8);
	wav.writeUInt32LE(16, 16);
	wav.writeUInt16LE(1, 20);
	wav.writeUInt16LE(1, 22);
	wav.writeUInt32LE(8000, 24);
	wav.writeUInt32LE(8000, 28);
	wav.writeUInt16LE(1, 32);
	wav.writeUInt16LE(8, 34);
	wav.write('data', 36);
	wav.writeUInt32LE(8000, 40);
	return `data:audio/wav;base64,${wav.toString('base64')}`;
};

// The test plays the display, so nothing depends on how fast the computer is.
const display = () => {
	let waiting = [];
	window.requestAnimationFrame = callback => waiting.push(callback);
	// Returns how many callbacks wait for the next frame.
	window.showFrame = now => {
		const callbacks = waiting;
		waiting = [];
		for (const callback of callbacks) {
			callback(now);
		}

		return waiting.length;
	};
};

test('an animation keeps to the frame rate limit', async ({page}) => {
	await open(page, '', {fps: 20}, display);
	const drawn = await page.evaluate(() => {
		const times = [];
		const draw = now => {
			times.push(now);
			requestAnimationFrame(draw);
		};

		requestAnimationFrame(draw);
		// 50 frames per second, then a break, then one that comes a little early and must not bring the next one forward.
		for (const now of [1000, 1020, 1040, 1060, 1080, 1100, 1120, 1140, 1160, 1180, 1200, 2000, 2020, 2040, 2060, 2099, 2119]) {
			showFrame(now);
		}

		return times;
	});
	expect(drawn).toEqual([1000, 1060, 1100, 1160, 1200, 2000, 2060, 2099]);
});

test('an animation that fails does not stop the others', async ({page}) => {
	const errors = [];
	page.on('pageerror', error => errors.push(error.message));
	await open(page, `<output></output><script>
		requestAnimationFrame(() => { throw new Error('broken'); });
		requestAnimationFrame(() => { document.querySelector('output').value = 'drawn'; });
	</script>`, {fps: 30});
	await expect(page.locator('output')).toHaveText('drawn');
	expect(errors).toEqual([expect.stringContaining('broken')]);
});

test('a cancelled animation leaves nothing running', async ({page}) => {
	await open(page, '', {fps: 10}, display);
	const result = await page.evaluate(() => {
		let isCalled = false;
		const cancelled = requestAnimationFrame(() => {
			isCalled = true;
		});
		cancelAnimationFrame(cancelled);
		const waiting = showFrame(1000);
		return {isCalled, waiting};
	});
	expect(result).toEqual({isCalled: false, waiting: 0});
});

test('the CSS of a site applies where the page forbids inline styles', async ({page}) => {
	await open(page, '<meta http-equiv="Content-Security-Policy" content="style-src \'none\'"><p>Text</p>', {
		css: '.is-wallgoat p { color: rgb(1, 2, 3); }',
	});
	await expect(page.getByText('Text')).toHaveCSS('color', 'rgb(1, 2, 3)');
});

test('an image fills the display unless the CSS of its site says otherwise', async ({page}) => {
	await page.setViewportSize({width: 1000, height: 600});
	// A browser that opens an image file writes such a size into the element.
	const html = '<img style="width: 40px; height: 20px" src="data:image/svg+xml,<svg xmlns=\'http://www.w3.org/2000/svg\' width=\'40\' height=\'20\'/>">';
	await open(page, html, image);
	const picture = page.locator('img');
	await expect.poll(() => picture.boundingBox()).toEqual({x: 0, y: 0, width: 1000, height: 600});
	await expect(picture).toHaveCSS('object-fit', 'cover');

	// The line of the manual.
	const own = await page.context().newPage();
	await open(own, html, {...image, css: `${image.css}video, img { object-fit: contain }`});
	await expect(own.locator('img')).toHaveCSS('object-fit', 'contain');
});

test('a video file repeats in a player without controls', async ({page}) => {
	// What a browser shows for a video file.
	await open(page, '<video controls autoplay name="media"></video>', {isVideo: true, mute: true});
	// Not a locator: on Linux, Playwright takes the request for the video, which has the address of
	// the page, for a navigation that never ends, and a locator waits for that.
	const videos = await page.evaluate(() => [...document.querySelectorAll('video')].map(
		({src, loop, autoplay, muted, controls}) => ({src, loop, autoplay, muted, controls}),
	));
	expect(videos).toEqual([{src: 'http://site.test/', loop: true, autoplay: true, muted: true, controls: false}]);
});

test('a still page shows its final look with live data', async ({page}) => {
	await open(page, `
		<style>
			@keyframes spin { to { rotate: 360deg; } }
			@keyframes appear { from { opacity: 0; } to { opacity: 1; } }
			#spinner { animation: spin 1s linear infinite; }
			#late { opacity: 0; animation: appear 60s 60s forwards; }
		</style>
		<div id="spinner">o</div>
		<div id="late">late</div>
		<svg><circle r="5"><animate attributeName="cx" from="0" to="90" dur="2s" repeatCount="indefinite"/></circle></svg>
		<output>0</output>
		<script>setInterval(() => { document.querySelector('output').value++; }, 100);</script>
	`, {still: true});
	await expect(page.locator('#late')).toHaveCSS('opacity', '1');
	await expect.poll(() => page.evaluate(() => document.getAnimations().filter(({playState}) => playState === 'running').length)).toBe(0);
	await expect.poll(() => page.evaluate(() => document.querySelector('svg').animationsPaused())).toBe(true);
	const count = Number(await page.locator('output').textContent());
	await expect.poll(async () => Number(await page.locator('output').textContent())).toBeGreaterThan(count);
});

test('one part of the page fills the display', async ({page}) => {
	await page.setViewportSize({width: 1000, height: 600});
	await open(page, `
		<style>body { margin: 50px; }</style>
		<h1>Heading</h1>
		<main><p>Text</p><div id="box"><div class="chart" style="width: 200px; height: 100px">old</div></div></main>
	`, {only: 'main .chart'});
	const chart = page.locator('.chart');
	await expect.poll(() => chart.boundingBox()).toEqual({x: 0, y: 50, width: 1000, height: 500});
	await expect(page.getByText('Heading')).toBeHidden();
	await expect(page.getByText('Text')).toBeHidden();
	// The WebKit of macOS 13.3, which no test runs, drops nested rules without a word.
	const nested = () => document.adoptedStyleSheets.flatMap(sheet => [...sheet.cssRules]).filter(rule => rule.cssRules?.length);
	expect(await page.evaluate(nested)).toEqual([]);

	await page.evaluate(() => {
		document.querySelector('#box').innerHTML = '<div class="chart" style="width: 100px; height: 100px">new</div>';
	});
	await expect.poll(() => chart.boundingBox(), 'the page replaced it').toEqual({x: 200, y: 0, width: 600, height: 600});
});

test('media in a covered page waits until somebody can see it', async ({page}) => {
	await open(page, `<audio autoplay muted loop src="${silence()}"></audio><video autoplay muted loop src="${silence()}"></video>`, {}, () => {
		// A test cannot cover the window, so it says what the browser would.
		window.isCovered = true;
		Object.defineProperty(document, 'hidden', {get: () => window.isCovered});
		window.plays = 0;
		document.addEventListener('play', () => {
			window.plays++;
		}, true);
	});
	const isPaused = () => page.evaluate(() => document.querySelector('audio').paused);
	await expect.poll(() => page.evaluate(() => plays), 'both tried to play').toBeGreaterThan(1);
	expect(await isPaused()).toBe(true);

	// The browser stops a removed video by itself, but only once, right after that.
	await page.evaluate(async () => {
		window.dropped = document.querySelector('video');
		dropped.remove();
		await new Promise(resolve => setTimeout(resolve, 100));
		isCovered = false;
		document.dispatchEvent(new Event('visibilitychange'));
	});
	await expect.poll(isPaused).toBe(false);
	expect(await page.evaluate(() => dropped.paused), 'the page has thrown it away').toBe(true);
});

test('a page cannot turn its sound on', async ({page}) => {
	await open(page, `<audio src="${silence()}"></audio>`, {mute: true});
	const audio = page.locator('audio');
	await audio.evaluate(element => {
		element.muted = false;
	});
	await expect(audio).toHaveJSProperty('muted', true);

	// Outside the page its events reach nobody else.
	await page.evaluate(src => {
		window.loose = new Audio(src);
		loose.loop = true;
		loose.play().catch(() => {});
	}, silence());
	expect(await page.evaluate(() => loose.muted)).toBe(true);
	await page.evaluate(() => {
		loose.muted = false;
	});
	await expect.poll(() => page.evaluate(() => loose.muted)).toBe(true);
});
