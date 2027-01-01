(({css, mute, isVideo, fps, still, only}) => {
	const mark = () => document.documentElement?.classList.add('is-wallgoat');
	mark();
	document.addEventListener('DOMContentLoaded', mark);

	// A constructed sheet still applies on sites whose CSP forbids inline styles.
	const sheet = new CSSStyleSheet();
	// Not `animation: none`: what fades in would never show. This jumps to the end.
	const stillness = `*, ::before, ::after {
		animation-duration: 1ms !important; animation-delay: 0s !important; animation-iteration-count: 1 !important;
		transition-duration: 1ms !important; transition-delay: 0s !important;
	}`;
	sheet.replaceSync((still ? stillness : '') + css);
	document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];

	if (fps > 0) {
		const native = window.requestAnimationFrame.bind(window);
		const interval = 1000 / fps;
		const waiting = new Map();
		let isPlanned = false;
		let last = 0;
		let id = 0;

		const plan = () => {
			if (!isPlanned) {
				isPlanned = true;
				native(frame);
			}
		};

		const frame = now => {
			isPlanned = false;
			if (waiting.size === 0) {
				return;
			}

			// Displays do not tick exactly, so a frame may come slightly early.
			if (now - last < interval - 2) {
				plan();
				return;
			}

			// Keeps the pace on average, but does not catch up after a break.
			last = now - last < 2 * interval ? last + interval : now;
			const newest = id;
			for (const [key, callback] of waiting) {
				// The callbacks add the ones for the next frame while these run.
				if (key > newest) {
					break;
				}

				waiting.delete(key);
				try {
					callback(now);
				} catch (error) {
					reportError(error);
				}
			}
		};

		window.requestAnimationFrame = callback => {
			waiting.set(++id, callback);
			plan();
			return id;
		};

		window.cancelAnimationFrame = key => {
			waiting.delete(key);
		};
	}

	if (still) {
		// ponytail: once a second also catches the ones that a page draws later.
		setInterval(() => {
			for (const svg of document.querySelectorAll('svg')) {
				svg.pauseAnimations();
			}
		}, 1000);
	}

	if (only) {
		const attribute = 'data-wallgoat-only';
		const part = new CSSStyleSheet();
		// Not nested: the WebKit of the oldest macOS that we support drops nested rules.
		part.replaceSync(`
			html:has([${attribute}]) body :not(:has([${attribute}]), [${attribute}], [${attribute}] *) { display: none !important; }
			html [${attribute}] {
				position: fixed !important; inset: 50% auto auto 50% !important; margin: 0 !important; max-width: none !important;
				width: var(--wallgoat-width) !important; transform: translate(-50%, -50%) scale(var(--wallgoat-scale)) !important;
			}
		`);
		document.adoptedStyleSheets = [...document.adoptedStyleSheets, part];

		const fit = new ResizeObserver(([{target, borderBoxSize: [size]}]) => {
			const scale = Math.min(innerWidth / size.inlineSize, innerHeight / size.blockSize);
			target.style.setProperty('--wallgoat-scale', scale);
		});
		const find = () => {
			// A page may replace the element, or draw it late.
			if (document.querySelector(`[${attribute}]`)) {
				return;
			}

			const element = document.querySelector(only);
			const {width, height} = element?.getBoundingClientRect() ?? {};
			if (width && height) {
				element.style.setProperty('--wallgoat-width', `${width}px`);
				element.setAttribute(attribute, '');
				fit.disconnect();
				fit.observe(element, {box: 'border-box'});
			}
		};

		document.addEventListener('DOMContentLoaded', find);
		setInterval(find, 1000);
	}

	if (isVideo) {
		// The browser made this page for the file. Its own player stops at the end, and WebKit
		// styles it with rules a page cannot override, so a plain one takes its place.
		document.addEventListener('DOMContentLoaded', () => {
			const video = document.createElement('video');
			Object.assign(video, {src: location.href, loop: true, autoplay: true, playsInline: true, muted: mute});
			document.querySelector('video')?.pause();
			document.body.replaceChildren(video);
		});
	}

	// A page that loads while windows cover it is hidden from the start, but still plays its videos.
	const held = new Set();
	document.addEventListener('play', ({target}) => {
		if (document.hidden && target instanceof HTMLMediaElement) {
			held.add(target);
			target.pause();
		}
	}, true);
	document.addEventListener('visibilitychange', () => {
		if (!document.hidden) {
			for (const media of held) {
				// The page cannot stop any more what it has thrown away.
				if (media.isConnected) {
					media.play().catch(() => {});
				}
			}

			held.clear();
		}
	});

	if (mute) {
		// ponytail: covers media elements in the top frame only; Web Audio and iframes need each engine's native mute.
		const silence = event => {
			if (event.target instanceof HTMLMediaElement) {
				event.target.muted = true;
			}
		};
		// The events of `new Audio()` never reach the document, because it is not in the page.
		const {play} = HTMLMediaElement.prototype;
		HTMLMediaElement.prototype.play = function () {
			this.muted = true;
			this.addEventListener('volumechange', silence);
			return play.call(this);
		};
		for (const type of ['play', 'volumechange', 'loadstart']) {
			document.addEventListener(type, silence, true);
		}
	}
})
