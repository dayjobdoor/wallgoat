import {expect, test} from '@playwright/test';

// Small, because without a graphics card the processor draws the pictures.
test.use({viewport: {width: 320, height: 200}});

for (const name of ['aurora', 'goat']) {
	test(`all pictures of the example ${name} can be drawn`, async ({page}) => {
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
