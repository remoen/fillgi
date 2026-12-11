// 마크다운 라이브 프리뷰 (Obsidian 방식): 서식은 바로 보이고, 커서가 있는 줄에서만 `##`, `**` 같은 기호가 드러난다.
// 문서 자체는 순수 마크다운 그대로 유지된다.
import { syntaxTree } from '@codemirror/language';
import { RangeSetBuilder, type EditorState } from '@codemirror/state';
import {
	Decoration,
	EditorView,
	ViewPlugin,
	WidgetType,
	type DecorationSet,
	type ViewUpdate
} from '@codemirror/view';

/** 커서 줄이 아니면 숨길 기호 노드 */
const HIDDEN_MARKS = new Set([
	'HeaderMark',
	'EmphasisMark',
	'CodeMark',
	'StrikethroughMark',
	'QuoteMark',
	'LinkMark',
	'URL'
]);

class BulletWidget extends WidgetType {
	eq() {
		return true;
	}
	toDOM() {
		const span = document.createElement('span');
		span.className = 'cm-lp-bullet';
		span.textContent = '•';
		return span;
	}
}

class CheckboxWidget extends WidgetType {
	constructor(
		readonly checked: boolean,
		readonly pos: number
	) {
		super();
	}
	eq(other: CheckboxWidget) {
		return other.checked === this.checked && other.pos === this.pos;
	}
	toDOM(view: EditorView) {
		const input = document.createElement('input');
		input.type = 'checkbox';
		input.className = 'cm-lp-task';
		input.checked = this.checked;
		input.addEventListener('mousedown', (e) => e.preventDefault());
		input.addEventListener('click', (e) => {
			e.preventDefault();
			// `[ ]` ↔ `[x]` : 괄호 안 한 글자만 바꾼다
			view.dispatch({
				changes: { from: this.pos + 1, to: this.pos + 2, insert: this.checked ? ' ' : 'x' }
			});
		});
		return input;
	}
	ignoreEvent() {
		return false;
	}
}

const bullet = Decoration.replace({ widget: new BulletWidget() });
const hide = Decoration.replace({});
const headingLine = (level: number) => Decoration.line({ class: `cm-lp-h${level}` });
const quoteLine = Decoration.line({ class: 'cm-lp-quote' });
const codeLine = Decoration.line({ class: 'cm-lp-codeblock' });

/** 선택 영역이 걸친 줄 번호들 */
function activeLines(state: EditorState): Set<number> {
	const lines = new Set<number>();
	for (const range of state.selection.ranges) {
		const first = state.doc.lineAt(range.from).number;
		const last = state.doc.lineAt(range.to).number;
		for (let n = first; n <= last; n++) lines.add(n);
	}
	return lines;
}

const isLinkTarget = (parent: string | undefined) => parent === 'Link' || parent === 'Image';

function build(view: EditorView): DecorationSet {
	const { state } = view;
	const active = view.hasFocus ? activeLines(state) : new Set<number>();
	// 줄 장식과 범위 장식을 위치순으로 모은 뒤 한 번에 넣는다 (RangeSetBuilder는 정렬된 입력만 받음)
	const items: { from: number; to: number; deco: Decoration }[] = [];

	for (const { from, to } of view.visibleRanges) {
		syntaxTree(state).iterate({
			from,
			to,
			enter(node) {
				const line = state.doc.lineAt(node.from);
				const onActive = active.has(line.number);
				const name = node.name;

				const heading = /^ATXHeading(\d)$/.exec(name);
				if (heading) {
					items.push({ from: line.from, to: line.from, deco: headingLine(+heading[1]) });
					return;
				}
				if (name === 'Blockquote') {
					for (let pos = node.from; pos <= node.to;) {
						const l = state.doc.lineAt(pos);
						items.push({ from: l.from, to: l.from, deco: quoteLine });
						pos = l.to + 1;
					}
					return;
				}
				if (name === 'FencedCode') {
					for (let pos = node.from; pos <= node.to;) {
						const l = state.doc.lineAt(pos);
						items.push({ from: l.from, to: l.from, deco: codeLine });
						pos = l.to + 1;
					}
					return false; // 코드 블록 안은 원문 그대로
				}
				if (onActive) return;

				if (name === 'HeaderMark') {
					// `## ` 뒤 공백까지 숨긴다
					const end = state.doc.sliceString(node.to, node.to + 1) === ' ' ? node.to + 1 : node.to;
					items.push({ from: node.from, to: end, deco: hide });
				} else if (name === 'ListMark') {
					const list = node.node.parent?.parent;
					if (list?.name === 'BulletList') {
						const task = node.node.nextSibling?.name === 'Task';
						// 체크박스가 있는 항목은 불릿 대신 체크박스만
						items.push({
							from: node.from,
							to: node.to + (task ? 1 : 0),
							deco: task ? hide : bullet
						});
					}
				} else if (name === 'TaskMarker') {
					const checked = /x/i.test(state.doc.sliceString(node.from, node.to));
					items.push({
						from: node.from,
						to: node.to,
						deco: Decoration.replace({ widget: new CheckboxWidget(checked, node.from) })
					});
				} else if (name === 'QuoteMark') {
					const end = state.doc.sliceString(node.to, node.to + 1) === ' ' ? node.to + 1 : node.to;
					items.push({ from: node.from, to: end, deco: hide });
				} else if (
					HIDDEN_MARKS.has(name) &&
					(name !== 'URL' || isLinkTarget(node.node.parent?.name))
				) {
					// URL은 [텍스트](주소), ![대체](주소)의 주소일 때만 숨긴다. 본문의 맨 주소와 <autolink>는 그대로 보인다
					items.push({ from: node.from, to: node.to, deco: hide });
				}
			}
		});
	}

	items.sort((a, b) => a.from - b.from || a.to - b.to);
	const builder = new RangeSetBuilder<Decoration>();
	let lastTo = -1;
	for (const { from, to, deco } of items) {
		// 겹치는 replace 장식은 건너뛴다
		if (from < lastTo && from !== to) continue;
		builder.add(from, to, deco);
		if (from !== to) lastTo = to;
	}
	return builder.finish();
}

export const livePreview = ViewPlugin.fromClass(
	class {
		decorations: DecorationSet;
		constructor(view: EditorView) {
			this.decorations = build(view);
		}
		update(u: ViewUpdate) {
			if (u.docChanged || u.selectionSet || u.viewportChanged || u.focusChanged) {
				this.decorations = build(u.view);
			}
		}
	},
	{ decorations: (v) => v.decorations }
);

/** daisyUI 테마 변수에 맞춘 에디터 스타일 */
export const livePreviewTheme = EditorView.theme({
	'&': { height: '100%', fontSize: '0.875rem', color: 'var(--color-base-content)' },
	'&.cm-focused': { outline: 'none' },
	'.cm-scroller': { fontFamily: 'inherit', lineHeight: '1.7', overflow: 'auto' },
	'.cm-content': { padding: '0 0 7rem', caretColor: 'var(--color-primary)' },
	'.cm-line': { padding: '0' },
	'.cm-cursor': { borderLeftColor: 'var(--color-primary)', borderLeftWidth: '2px' },
	'&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': {
		backgroundColor: 'color-mix(in oklab, var(--color-accent) 45%, transparent) !important'
	},
	'.cm-placeholder': { color: 'color-mix(in oklab, var(--color-base-content) 40%, transparent)' },
	'.cm-lp-h1': { fontSize: '1.5em', fontWeight: '700', lineHeight: '1.4', paddingTop: '0.4em' },
	'.cm-lp-h2': { fontSize: '1.25em', fontWeight: '700', lineHeight: '1.4', paddingTop: '0.6em' },
	'.cm-lp-h3': { fontSize: '1.1em', fontWeight: '600', paddingTop: '0.4em' },
	'.cm-lp-h4, .cm-lp-h5, .cm-lp-h6': { fontWeight: '600' },
	'.cm-lp-bullet': { color: 'var(--color-secondary)', padding: '0 0.35em 0 0.1em' },
	'.cm-lp-task': {
		accentColor: 'var(--color-primary)',
		margin: '0 0.4em 0 0',
		verticalAlign: '-0.15em',
		cursor: 'pointer'
	},
	'.cm-lp-quote': {
		borderLeft: '3px solid var(--color-accent)',
		paddingLeft: '0.75em !important',
		color: 'color-mix(in oklab, var(--color-base-content) 70%, transparent)'
	},
	'.cm-lp-codeblock': {
		fontFamily: 'ui-monospace, monospace',
		fontSize: '0.85em',
		backgroundColor: 'var(--color-base-200)',
		padding: '0 0.75em !important'
	}
});
