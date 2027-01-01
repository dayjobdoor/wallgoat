import {expect, test} from '@playwright/test';

const url = new URL('../examples/aurora/index.html', import.meta.url).href;

// Small, because without a graphics card the processor draws the pictures.
test.use({viewport: {width: 320, height: 200}});

test('the clock of the example turns with the minute', async ({page}) => {
	await page.addInitScript(() => {
		HTMLCanvasElement.prototype.getContext = () => null;
	});
	await page.clock.install({time: new Date(2027, 0, 1, 23, 58, 30)});
	await page.goto(url);
	await expect(page.locator('#time')).toHaveText('23:58');
	await page.clock.runFor(30_000);
	await expect(page.locator('#time')).toHaveText('23:59');
	await page.clock.runFor(60_000);
	await expect(page.locator('#time')).toHaveText('00:00');
});

test('the aurora of the example moves, but not when the system asks for less motion', async ({page}) => {
	await page.addInitScript(() => {
		window.pictures = 0;
		const draw = WebGLRenderingContext.prototype.drawArrays;
		WebGLRenderingContext.prototype.drawArrays = function (...values) {
			window.pictures++;
			draw.apply(this, values);
		};
	});
	// The page measures how fast it draws. This clock stands still meanwhile, so it is always fast.
	await page.clock.install({time: new Date(2027, 0, 1, 12, 0, 1)});
	await page.clock.pauseAt(new Date(2027, 0, 1, 12, 0, 2));
	await page.goto(url);
	test.skip(await page.evaluate(() => !document.createElement('canvas').getContext('webgl')), 'this browser has no WebGL');
	const picturesIn = async seconds => {
		const before = await page.evaluate(() => window.pictures);
		await page.clock.runFor(seconds * 1000);
		return await page.evaluate(() => window.pictures) - before;
	};
	await page.clock.runFor(2000);
	expect(await picturesIn(2)).toBeGreaterThan(10);
	await page.emulateMedia({reducedMotion: 'reduce'});
	await page.reload();
	await page.clock.runFor(2000);
	expect(await picturesIn(2)).toBe(0);
});

for (const name of ['aurora', 'goat']) {
	test(`the landscape of the example ${name} can be drawn`, async ({page}) => {
		// A mistake in a shader makes no error, only an empty picture.
		await page.addInitScript(() => {
			window.problems = [];
			const link = WebGLRenderingContext.prototype.linkProgram;
			WebGLRenderingContext.prototype.linkProgram = function (program) {
				link.call(this, program);
				if (!this.getProgramParameter(program, this.LINK_STATUS)) {
					window.problems.push(this.getProgramInfoLog(program), ...this.getAttachedShaders(program).map(shader => this.getShaderInfoLog(shader)));
				}
			};
		});
		await page.goto(new URL(`../examples/${name}/index.html`, import.meta.url).href);
		test.skip(await page.evaluate(() => !document.createElement('canvas').getContext('webgl')), 'this browser has no WebGL');
		expect(await page.evaluate(() => window.problems)).toEqual([]);
	});
}
