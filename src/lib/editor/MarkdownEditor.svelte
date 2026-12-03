<script lang="ts">
	import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
	import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
	import { EditorState } from '@codemirror/state';
	import { EditorView, keymap, placeholder as placeholderExt } from '@codemirror/view';
	import { untrack } from 'svelte';
	import { markdownHighlight } from './highlight.ts';
	import { livePreview, livePreviewTheme } from './livePreview.ts';
	import { mathPreview, mathTheme } from './math.ts';

	let {
		value,
		onchange,
		placeholder = ''
	}: { value: string; onchange: (value: string) => void; placeholder?: string } = $props();

	let view: EditorView | undefined;

	// 초기값만 읽는다. 추적하면 입력할 때마다 attachment가 다시 실행되어 에디터가 새로 만들어진다.
	function mount(el: HTMLElement) {
		untrack(() => create(el));
		return () => {
			view?.destroy();
			view = undefined;
		};
	}

	function create(el: HTMLElement) {
		view = new EditorView({
			parent: el,
			state: EditorState.create({
				doc: value,
				extensions: [
					history(),
					keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
					markdown({ base: markdownLanguage }),
					markdownHighlight,
					livePreview,
					livePreviewTheme,
					mathPreview,
					mathTheme,
					EditorView.lineWrapping,
					placeholderExt(placeholder),
					EditorView.updateListener.of((u) => {
						if (u.docChanged) onchange(u.state.doc.toString());
					})
				]
			})
		});
	}

	// 바깥에서 내용이 바뀌면(예: 요약 생성) 에디터에 반영. 직접 입력한 변경은 이미 같으므로 무시된다.
	$effect(() => {
		const next = value;
		if (view && next !== view.state.doc.toString()) {
			view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: next } });
		}
	});
</script>

<div class="h-full" {@attach mount}></div>
