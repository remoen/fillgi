<script lang="ts">
	import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
	import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
	import { Compartment, EditorState } from '@codemirror/state';
	import { EditorView, keymap, placeholder as placeholderExt } from '@codemirror/view';
	import { untrack } from 'svelte';
	import { markdownHighlight } from './highlight.ts';
	import { livePreview, livePreviewTheme } from './livePreview.ts';
	import { mathPreview, mathTheme } from './math.ts';

	let {
		value,
		onchange,
		placeholder = '',
		readonly = false
	}: {
		value: string;
		onchange: (value: string) => void;
		placeholder?: string;
		readonly?: boolean;
	} = $props();

	let view: EditorView | undefined;
	const editable = new Compartment();
	const editableExt = (ro: boolean) => [EditorState.readOnly.of(ro), EditorView.editable.of(!ro)];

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
					editable.of(editableExt(readonly)),
					EditorView.updateListener.of((u) => {
						if (u.docChanged) onchange(u.state.doc.toString());
					})
				]
			})
		});
	}

	$effect(() => {
		const ro = readonly;
		view?.dispatch({ effects: editable.reconfigure(editableExt(ro)) });
	});

	// 바깥에서 내용이 바뀌면(예: 요약 생성) 에디터에 반영. 직접 입력한 변경은 이미 같으므로 무시된다.
	$effect(() => {
		const next = value;
		if (view && next !== view.state.doc.toString()) {
			view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: next } });
		}
	});
</script>

<div class="h-full" {@attach mount}></div>
