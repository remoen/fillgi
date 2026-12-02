import { invoke } from '@tauri-apps/api/core';
import type { InputDevice, ModelInfo, SessionConfig } from './types.ts';

export const listModels = () => invoke<ModelInfo[]>('list_models');

export const listInputDevices = () => invoke<InputDevice[]>('list_input_devices');

/** 모델을 로드하고 캡처를 시작한다. 진행 상황은 `session:status` 이벤트로 전달된다. */
export const startSession = (config: SessionConfig) => invoke<string>('start_session', { config });

export const stopSession = () => invoke<void>('stop_session');
