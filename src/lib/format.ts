/** 밀리초 → `m:ss` 또는 `h:mm:ss` */
export function formatTimestamp(ms: number): string {
	const total = Math.floor(ms / 1000);
	const h = Math.floor(total / 3600);
	const m = Math.floor((total % 3600) / 60);
	const s = String(total % 60).padStart(2, '0');
	return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}

/** 밀리초 → `1시간 5분`, `12분`, `40초` */
export function formatDuration(ms: number): string {
	const total = Math.round(ms / 1000);
	if (total < 60) return `${total}초`;
	const h = Math.floor(total / 3600);
	const m = Math.floor((total % 3600) / 60);
	return h > 0 ? `${h}시간 ${m}분` : `${m}분`;
}

const dayFmt = new Intl.DateTimeFormat('ko-KR', { month: 'long', day: 'numeric' });
const timeFmt = new Intl.DateTimeFormat('ko-KR', { hour: '2-digit', minute: '2-digit' });
const fullFmt = new Intl.DateTimeFormat('ko-KR', { dateStyle: 'long', timeStyle: 'short' });

export const formatTime = (epochMs: number) => timeFmt.format(epochMs);
export const formatDateTime = (epochMs: number) => fullFmt.format(epochMs);

function startOfDay(epochMs: number): number {
	const d = new Date(epochMs);
	d.setHours(0, 0, 0, 0);
	return d.getTime();
}

/** dock 그룹 이름: 오늘 / 어제 / 이번 주 / 12월 1일 */
export function dayGroup(epochMs: number, now = Date.now()): string {
	const days = Math.round((startOfDay(now) - startOfDay(epochMs)) / 86_400_000);
	if (days <= 0) return '오늘';
	if (days === 1) return '어제';
	if (days < 7) return '이번 주';
	return dayFmt.format(epochMs);
}

export function formatBytes(bytes: number): string {
	const units = ['B', 'KB', 'MB', 'GB'];
	let i = 0;
	while (bytes >= 1024 && i < units.length - 1) {
		bytes /= 1024;
		i++;
	}
	return `${bytes.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}
