// Typed event subscriptions. Each returns an unlisten function.
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  EVT_DEPS_CHANGED,
  EVT_DEPS_PROGRESS,
  EVT_CLOSING_WITH_ROOM,
  EVT_FILES_DROPPED,
  EVT_FILES_OVER,
  EVT_FULL_SCREEN,
  EVT_HIDDEN_TO_TRAY,
  EVT_JOB_REMOVED,
  EVT_JOB_UPDATE,
  EVT_KARAOKE_CHECK,
  EVT_KARAOKE_PREP,
  EVT_KARAOKE_SING,
  EVT_KARAOKE_SONGS,
  EVT_KARAOKE_VOICE,
  EVT_OPEN_URL,
  EVT_QUEUE_SCHEDULE,
  EVT_ROOM_SERVER,
  EVT_ROOM_UPDATE,
  EVT_SEPARATION_UPDATE,
  EVT_TELEGRAM_SEND,
  EVT_TELEGRAM_STATUS,
  EVT_TRANSCRIPT_UPDATE,
  type DepProgress,
  type DepsReport,
  type Job,
  type JobId,
  type KaraokePrep,
  type QueueSchedule,
  type Room,
  type RoomServer,
  type SeparationJob,
  type SingState,
  type SingVoice,
  type SoundCheck,
  type TelegramSend,
  type TelegramStatus,
  type TranscriptJob,
} from "./types";

export const events = {
  onJobUpdate: (cb: (job: Job) => void): Promise<UnlistenFn> =>
    listen<Job>(EVT_JOB_UPDATE, (e) => cb(e.payload)),
  onJobRemoved: (cb: (id: JobId) => void): Promise<UnlistenFn> =>
    listen<JobId>(EVT_JOB_REMOVED, (e) => cb(e.payload)),
  onQueueSchedule: (cb: (s: QueueSchedule) => void): Promise<UnlistenFn> =>
    listen<QueueSchedule>(EVT_QUEUE_SCHEDULE, (e) => cb(e.payload)),
  onTranscriptUpdate: (cb: (job: TranscriptJob) => void): Promise<UnlistenFn> =>
    listen<TranscriptJob>(EVT_TRANSCRIPT_UPDATE, (e) => cb(e.payload)),
  onSeparationUpdate: (cb: (job: SeparationJob) => void): Promise<UnlistenFn> =>
    listen<SeparationJob>(EVT_SEPARATION_UPDATE, (e) => cb(e.payload)),
  onKaraokePrep: (cb: (prep: KaraokePrep) => void): Promise<UnlistenFn> =>
    listen<KaraokePrep>(EVT_KARAOKE_PREP, (e) => cb(e.payload)),
  /** The songs changed: read them again. */
  onKaraokeSongs: (cb: () => void): Promise<UnlistenFn> => listen(EVT_KARAOKE_SONGS, () => cb()),
  onKaraokeSing: (cb: (state: SingState) => void): Promise<UnlistenFn> =>
    listen<SingState>(EVT_KARAOKE_SING, (e) => cb(e.payload)),
  /** What the microphone hears while somebody sings with points. */
  onKaraokeVoice: (cb: (voice: SingVoice) => void): Promise<UnlistenFn> =>
    listen<SingVoice>(EVT_KARAOKE_VOICE, (e) => cb(e.payload)),
  onKaraokeCheck: (cb: (check: SoundCheck) => void): Promise<UnlistenFn> =>
    listen<SoundCheck>(EVT_KARAOKE_CHECK, (e) => cb(e.payload)),
  onRoomUpdate: (cb: (room: Room) => void): Promise<UnlistenFn> =>
    listen<Room>(EVT_ROOM_UPDATE, (e) => cb(e.payload)),
  onRoomServer: (cb: (server: RoomServer) => void): Promise<UnlistenFn> =>
    listen<RoomServer>(EVT_ROOM_SERVER, (e) => cb(e.payload)),
  onTelegramStatus: (cb: (status: TelegramStatus) => void): Promise<UnlistenFn> =>
    listen<TelegramStatus>(EVT_TELEGRAM_STATUS, (e) => cb(e.payload)),
  onTelegramSend: (cb: (send: TelegramSend) => void): Promise<UnlistenFn> =>
    listen<TelegramSend>(EVT_TELEGRAM_SEND, (e) => cb(e.payload)),
  onDepsProgress: (cb: (p: DepProgress) => void): Promise<UnlistenFn> =>
    listen<DepProgress>(EVT_DEPS_PROGRESS, (e) => cb(e.payload)),
  onDepsChanged: (cb: (r: DepsReport) => void): Promise<UnlistenFn> =>
    listen<DepsReport>(EVT_DEPS_CHANGED, (e) => cb(e.payload)),
  /** A browser link is waiting: take it with `api.takePendingUrl()`. */
  onOpenUrl: (cb: () => void): Promise<UnlistenFn> => listen(EVT_OPEN_URL, () => cb()),
  /** The window's X hid ymd to the tray for the first time. */
  onHiddenToTray: (cb: () => void): Promise<UnlistenFn> => listen(EVT_HIDDEN_TO_TRAY, () => cb()),
  /** The window's X was pressed with the own room open: ask what to do with it. */
  onClosingWithRoom: (cb: () => void): Promise<UnlistenFn> =>
    listen(EVT_CLOSING_WITH_ROOM, () => cb()),
  /** The window takes the whole screen, or not any more: the system can do it too. */
  onFullScreen: (cb: (on: boolean) => void): Promise<UnlistenFn> =>
    listen<boolean>(EVT_FULL_SCREEN, (e) => cb(e.payload)),
  /** Files are dragged over the window, or not any more. */
  onFilesOver: (cb: (over: boolean) => void): Promise<UnlistenFn> =>
    listen<boolean>(EVT_FILES_OVER, (e) => cb(e.payload)),
  /** Files were dropped on the window: `api.filesAddDropped()` adds them, or
   * `api.filesForgetDropped()` if it can't be now. */
  onFilesDropped: (cb: () => void): Promise<UnlistenFn> => listen(EVT_FILES_DROPPED, () => cb()),
};
