import DOMPurify from 'dompurify';
import { marked } from 'marked';

/** 마크다운 → 정화된 HTML. 요약 노트는 사용자/LLM이 쓴 로컬 파일이므로 항상 sanitize 한다. */
export function renderMarkdown(src: string): string {
	return DOMPurify.sanitize(marked.parse(src, { async: false, gfm: true, breaks: true }));
}
