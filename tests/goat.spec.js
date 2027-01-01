import {expect, test} from '@playwright/test';

const open = (page, hour) => page.goto(new URL(`../examples/goat/index.html?hour=${hour}`, import.meta.url).href);

// Without a graphics card the pictures take all of the processor, and nothing here looks at them.
test.beforeEach(({page}) => page.addInitScript(() => {
	HTMLCanvasElement.prototype.getContext = () => null;
}));

// The goat falls silent after some seconds, which on a slow computer may be before the test has looked.
const stopTimers = async page => {
	await page.clock.install({time: 0});
	await page.clock.pauseAt(1000);
};

test('the goat of the example sleeps at night', async ({page}) => {
	await open(page, 12);
	await expect(page.getByRole('button')).toHaveAccessibleName('Goat');
	await open(page, 23);
	await expect(page.getByRole('button')).toHaveAccessibleName('Goat, asleep');
});

test('the goat of the example takes any hour', async ({page}) => {
	for (const [hour, name] of [[-1, 'Goat, asleep'], [24, 'Goat, asleep'], [36, 'Goat']]) {
		await open(page, hour);
		await expect(page.getByRole('button')).toHaveAccessibleName(name);
	}
});

test('the goat of the example speaks only when asked', async ({page}) => {
	await stopTimers(page);
	await open(page, 12);
	await expect(page.getByRole('status')).toBeEmpty();
	const goat = page.getByRole('button', {name: 'Goat'});
	await goat.click();
	await expect(page.getByRole('status')).not.toBeEmpty();
	const first = await page.getByRole('status').textContent();
	await goat.press('Enter');
	await expect(page.getByRole('status')).not.toHaveText(first);
	await page.clock.runFor(6000);
	await expect(page.getByRole('status')).toBeEmpty();
});

test('the goat of the example says one line while a key is held down', async ({page}) => {
	await stopTimers(page);
	await open(page, 12);
	await page.getByRole('button', {name: 'Goat'}).focus();
	await page.keyboard.down('Enter');
	const first = await page.getByRole('status').textContent();
	expect(first).not.toBe('');
	// Playwright sends a second `down` as a repeat.
	await page.keyboard.down('Enter');
	expect(await page.getByRole('status').textContent()).toBe(first);
});

test('the goat of the example keeps still when the system asks for less motion', async ({page}) => {
	await page.emulateMedia({reducedMotion: 'reduce'});
	await open(page, 23);
	await page.getByRole('button').click();
	const moving = await page.evaluate(() => {
		document.body.classList.add('snore');
		return document.getAnimations().filter(({animationName}) => animationName).length;
	});
	expect(moving).toBe(0);
	await expect(page.locator('#zzz')).toHaveCSS('opacity', '1');
});
