// LaTeX 수식 라이브 프리뷰 (KaTeX): `$...$` 인라인, `$$...$$` 블록.
// 커서가 걸친 줄에서는 원문을 보여주고, 나머지는 렌더링한다. 문서는 `$` 그대로 저장된다.
// 블록 장식(줄 전체 교체)은 ViewPlugin이 아닌 StateField에서만 줄 수 있어 따로 둔다.
import katex from 'katex';
import 'katex/dist/katex.min.css';
import { syntaxTree } from '@codemirror/language';
import { RangeSetBuilder, StateField, type EditorState } from '@codemirror/state';
import { Decoration, EditorView, WidgetType, type DecorationSet } from '@codemirror/view';

class MathWidget extends WidgetType {
	constructor(
		readonly tex: string,
		readonly display: boolean
	) {
		super();
	}
	eq(other: MathWidget) {
		return other.tex === this.tex && other.display === this.display;
	}
	toDOM() {
		const el = document.createElement(this.display ? 'div' : 'span');
		el.className = this.display ? 'cm-lp-math-block' : 'cm-lp-math';
		katex.render(this.tex, el, { displayMode: this.display, throwOnError: false });
		return el;
	}
	// 클릭하면 에디터가 커서를 옮기도록 (그러면 그 줄의 원문이 드러난다)
	ignoreEvent() {
		return false;
	}
}

const BLOCK = /\$\$([\s\S]+?)\$\$/g;
// `$5와 $10` 같은 금액은 피한다: 여는 `$` 뒤와 닫는 `$` 앞은 공백이 아니고, 닫는 `$` 뒤는 숫자가 아님
const INLINE = /(?<![\\$])\$(?![\s$])([^$\n]+?)(?<![\s\\])\$(?![\d$])/g;

const CODE_NODES = new Set(['InlineCode', 'FencedCode', 'CodeBlock']);

/** 코드 안의 `$`는 수식이 아니다 */
function inCode(state: EditorState, pos: number): boolean {
	let node = syntaxTree(state).resolveInner(pos, 1);
	for (;;) {
		if (CODE_NODES.has(node.name)) return true;
		if (!node.parent) return false;
		node = node.parent;
	}
}

function touchesSelection(state: EditorState, from: number, to: number): boolean {
	const first = state.doc.lineAt(from).from;
	const last = state.doc.lineAt(to).to;
	return state.selection.ranges.some((r) => r.to >= first && r.from <= last);
}

function build(state: EditorState): DecorationSet {
	const text = state.doc.toString();
	const items: { from: number; to: number; deco: Decoration }[] = [];
	const taken: [number, number][] = [];

	for (const m of text.matchAll(BLOCK)) {
		const from = m.index;
		const to = from + m[0].length;
		taken.push([from, to]);
		if (inCode(state, from) || touchesSelection(state, from, to)) continue;
		// 줄 전체를 차지하면 블록으로, 문장 중간이면 인라인 자리에 display 수식으로
		const block = state.doc.lineAt(from).from === from && state.doc.lineAt(to).to === to;
		items.push({
			from,
			to,
			deco: Decoration.replace({ widget: new MathWidget(m[1].trim(), true), block })
		});
	}

	for (const m of text.matchAll(INLINE)) {
		const from = m.index;
		const to = from + m[0].length;
		if (taken.some(([a, b]) => from < b && to > a)) continue;
		if (inCode(state, from) || touchesSelection(state, from, to)) continue;
		items.push({ from, to, deco: Decoration.replace({ widget: new MathWidget(m[1], false) }) });
	}

	items.sort((a, b) => a.from - b.from);
	const builder = new RangeSetBuilder<Decoration>();
	for (const { from, to, deco } of items) builder.add(from, to, deco);
	return builder.finish();
}

export const mathPreview = StateField.define<DecorationSet>({
	create: build,
	update(value, tr) {
		return tr.docChanged || tr.selection ? build(tr.state) : value;
	},
	provide: (field) => EditorView.decorations.from(field)
});

export const mathTheme = EditorView.theme({
	'.cm-lp-math': { cursor: 'text' },
	'.cm-lp-math-block': { padding: '0.5em 0', cursor: 'text', overflowX: 'auto' },
	'.cm-lp-math-block .katex-display': { margin: '0' }
});
