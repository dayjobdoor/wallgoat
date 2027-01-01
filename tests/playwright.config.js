import {defineConfig} from '@playwright/test';

export default defineConfig({
	testDir: '.',
	fullyParallel: true,
	forbidOnly: Boolean(process.env.CI),
	// WebKit draws the pages on the Mac and Linux, Chromium on Windows.
	projects: [
		{name: 'webkit', use: {browserName: 'webkit'}},
		{name: 'chromium', use: {
			browserName: 'chromium',
			// As in the app.
			launchOptions: {args: ['--autoplay-policy=no-user-gesture-required']},
		}},
	],
});
