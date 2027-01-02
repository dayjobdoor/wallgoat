// The app knows the language of the system. A web view on the Mac does not always.
const isJapanese = new URLSearchParams(location.search).get('lang') === 'ja';

export const text = (english, japanese) => isJapanese ? japanese : english;

// By the text in index.html.
const japanese = {
	'Wallgoat Settings': 'Wallgoat の設定',
	Sites: 'サイト',
	'Add site': 'サイトを追加',
	Export: '書き出す',
	Import: '取り込む',
	Wallpaper: '壁紙',
	'Show wallpaper': '壁紙を表示する',
	'Mute audio and video': '音を消す',
	'Turn off while on battery': 'バッテリー使用中は壁紙を消す',
	'Start at login': 'ログイン時に起動する',
	'macOS does not allow Wallgoat to start at login.': 'macOS が Wallgoat のログイン時の起動を許可していません。',
	'Open System Settings': 'システム設定を開く',
	'Look for a new version once a day': '新しいバージョンを 1 日 1 回確認する',
	'Next site every': '自動で切り替える間隔',
	'minutes (0 = never)': '分（0 = しない）',
	'Next, previous, random and the timer use only favorites': '次・前・ランダム・自動の切り替えをお気に入りだけにする',
	'Limit animations to': 'アニメーションの上限',
	'frames per second (0 = no limit)': 'フレーム/秒（0 = 制限なし）',
	Opacity: '不透明度',
	'Main display': 'メインの画面',
	'Show on all displays. Sound and browsing mode stay on the main one': 'すべての画面に表示する（音と操作モードはメインの画面だけ）',
	Save: '保存',
	'Show this site': 'このサイトを表示',
	'URL, or the path of a folder, page, image or video': 'URL、またはフォルダ・ページ・画像・動画のパス',
	Title: 'タイトル',
	'Favorite. Comes first in the tray menu': 'お気に入り（トレイメニューの先頭に並ぶ）',
	'Invert colors': '色を反転する',
	'Stop animations, which saves power. Data stays live': 'アニメーションを止めて電力を節約する（データは更新される）',
	'Reload every': '再読み込みの間隔',
	'Switch to it at': 'このサイトに切り替える時刻',
	'Switch to it when the system turns': 'このサイトに切り替える外観モード',
	'(never)': '（なし）',
	light: 'ライト',
	dark: 'ダーク',
	'Part of the page, custom CSS and JavaScript': 'ページの一部だけ表示、独自の CSS と JavaScript',
	'Show only the element with this CSS selector': 'この CSS セレクターの要素だけを表示',
	Remove: '削除',
};

if (isJapanese) {
	document.documentElement.lang = 'ja';
	for (const root of [document, ...[...document.querySelectorAll('template')].map(({content}) => content)]) {
		const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
		while (walker.nextNode()) {
			const node = walker.currentNode;
			const english = node.data.trim();
			if (Object.hasOwn(japanese, english)) {
				node.data = node.data.replace(english, japanese[english]);
			}
		}
	}
}
