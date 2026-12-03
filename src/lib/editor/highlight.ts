import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { tags as t } from '@lezer/highlight';

/** 인라인 서식 (굵게/기울임/코드/링크). 제목 크기는 livePreview의 줄 장식이 맡는다. */
export const markdownHighlight = syntaxHighlighting(
	HighlightStyle.define([
		{ tag: t.strong, fontWeight: '700' },
		{ tag: t.emphasis, fontStyle: 'italic' },
		{ tag: t.strikethrough, textDecoration: 'line-through', opacity: '0.6' },
		{
			tag: t.monospace,
			fontFamily: 'ui-monospace, monospace',
			fontSize: '0.88em',
			backgroundColor: 'var(--color-base-200)',
			borderRadius: '0.25rem',
			padding: '0.05em 0.3em'
		},
		{ tag: t.link, color: 'var(--color-primary)', textDecoration: 'underline' },
		{ tag: t.url, color: 'color-mix(in oklab, var(--color-base-content) 50%, transparent)' },
		{
			tag: [t.processingInstruction, t.meta],
			color: 'color-mix(in oklab, var(--color-base-content) 40%, transparent)'
		},
		{ tag: t.heading, fontWeight: '700' }
	])
);
