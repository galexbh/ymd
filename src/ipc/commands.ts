// Typed wrappers for every Tauri command. The only place `invoke` is called.
import { invoke } from "@tauri-apps/api/core";
import type {
  Album,
  AlbumItemsChange,
  Browser,
  BrowserInfo,
  CharacterTrial,
  CommandError,
  CookieFileInfo,
  CookieSource,
  CookieTestResult,
  DepId,
  DepsReport,
  EnqueueRequest,
  ExtensionStatus,
  FilesAdded,
  GalleryCharacter,
  GalleryVenue,
  IncludedArt,
  HistoryPage,
  HistoryQuery,
  ItemAlbums,
  Job,
  JobId,
  KaraokeCharacter,
  KaraokeFound,
  KaraokeLyrics,
  KaraokeNote,
  KaraokeOptions,
  KaraokePrep,
  KaraokePrepRequest,
  KaraokePulse,
  KaraokeSong,
  KaraokeVenue,
  LyricLineEdit,
  MediaRef,
  OpenTarget,
  OwnedItem,
  PendingJob,
  ProbeResult,
  RemovalPreview,
  Room,
  RoomMe,
  RoomServer,
  RoomSheet,
  RoomSingRequest,
  SeparateRequest,
  SeparationJob,
  SeparationOptions,
  Settings,
  SingDifficulty,
  SingOrder,
  SingRequest,
  SingState,
  SiteCredential,
  SoundCheck,
  SoundCheckRequest,
  SoundDevices,
  TelegramSend,
  TelegramStatus,
  TranscribeRequest,
  TranscriptJob,
  VenueTrial,
} from "./types";

export function isCommandError(e: unknown): e is CommandError {
  return typeof e === "object" && e !== null && "code" in e && "detail" in e;
}

/** Normalizes any rejection into a CommandError. */
export function toCommandError(e: unknown): CommandError {
  if (isCommandError(e)) return e;
  return { code: "unknown", detail: e instanceof Error ? e.message : String(e) };
}

export const api = {
  // deps
  depsReport: (checkLatest = false) => invoke<DepsReport>("deps_report", { checkLatest }),
  /** canceled with `depsCancel`, the report says that it is still as it was */
  depsInstall: (id: DepId) => invoke<DepsReport>("deps_install", { id }),
  /** what a transcript could not be translated without: the translator, if it is not there, and
   * the languages it said; canceled like any other install */
  translatorInstall: (runId: string) => invoke<DepsReport>("translator_install", { runId }),
  /** the same of a separation: the separator, and the model of the quality it asked for */
  separatorInstall: (runId: string) => invoke<DepsReport>("separator_install", { runId }),
  depsCancel: (id: DepId) => invoke<void>("deps_cancel", { id }),
  depsRemove: (id: DepId) => invoke<DepsReport>("deps_remove", { id }),
  depsInstallRecommended: () => invoke<DepsReport>("deps_install_recommended"),

  // jobs
  probe: (url: string) => invoke<ProbeResult>("probe", { url }),
  enqueue: (req: EnqueueRequest) => invoke<Job>("enqueue", { req }),
  jobsList: () => invoke<Job[]>("jobs_list"),
  jobCancel: (id: JobId) => invoke<void>("job_cancel", { id }),
  /** all at once; a running one is announced as paused when yt-dlp has stopped */
  jobsPause: (ids: JobId[]) => invoke<void>("jobs_pause", { ids }),
  jobRetry: (id: JobId) => invoke<Job>("job_retry", { id }),
  jobRemove: (id: JobId) => invoke<void>("job_remove", { id }),
  jobsClearFinished: () => invoke<JobId[]>("jobs_clear_finished"),
  jobsNextSeq: () => invoke<number>("jobs_next_seq"),
  /** hold queued jobs until `at` (RFC 3339); null clears it and starts them now */
  queueSchedule: (at: string | null) => invoke<string | null>("queue_schedule", { at }),
  queueScheduleGet: () => invoke<string | null>("queue_schedule_get"),
  /** downloads a previous session left unfinished */
  jobsPending: () => invoke<PendingJob[]>("jobs_pending"),
  /** goes on with paused downloads and with the ones a previous session left (of these, not
   * the ones that need a secret), with their id and number */
  jobsResume: (ids: JobId[]) => invoke<Job[]>("jobs_resume", { ids }),
  /** forgets them and deletes their partial files */
  jobsDiscardPending: (ids: JobId[]) => invoke<void>("jobs_discard_pending", { ids }),

  /** opens a finished download or one of ymd's folders with the system's default app */
  openItem: (target: OpenTarget) => invoke<void>("open_item", { target }),
  /** opens a web page in the default browser; anything but http(s) is refused */
  openLink: (url: string) => invoke<void>("open_link", { url }),

  // history
  historyQuery: (query: HistoryQuery) => invoke<HistoryPage>("history_query", { query }),
  historyDelete: (id: number) => invoke<void>("history_delete", { id }),
  historyClear: () => invoke<void>("history_clear"),
  /** how many entries `historyClearMissing` would remove, in the whole catalog */
  historyMissing: () => invoke<number>("history_missing"),
  /** forgets the entries whose file was moved or deleted; keeps those on an unplugged drive */
  historyClearMissing: () => invoke<void>("history_clear_missing"),
  /** the newest entry of each kind that holds each video whole, with its file still there */
  historyOwned: (videos: MediaRef[]) => invoke<OwnedItem[]>("history_owned", { videos }),
  /** in no order that means something: `store/albums.ts` puts them in the one of the language */
  albumsList: () => invoke<Album[]>("albums_list"),
  /** the name comes back clean: in one line, without what cannot be seen and with its limit */
  albumCreate: (name: string) => invoke<Album>("album_create", { name }),
  albumRename: (id: number, name: string) => invoke<void>("album_rename", { id, name }),
  /** its entries stay in the catalog */
  albumDelete: (id: number) => invoke<void>("album_delete", { id }),
  albumItemsChange: (change: AlbumItemsChange) => invoke<void>("album_items_change", { change }),
  /** the albums of these entries; one that is gone is not in the answer */
  albumsOf: (itemIds: number[]) => invoke<ItemAlbums[]>("albums_of", { itemIds }),
  /** asks for sounds and videos of the person and adds them, also to `album`; null when the dialog is
   * cancelled. Which ones, only the dialog says */
  filesAdd: (album: number | null) => invoke<FilesAdded | null>("files_add", { album }),
  /** adds what was dropped on the window the last time, also to `album`, once */
  filesAddDropped: (album: number | null) => invoke<FilesAdded>("files_add_dropped", { album }),
  /** what was dropped is not going to be added */
  filesForgetDropped: () => invoke<void>("files_forget_dropped"),

  // transcripts
  /** asks for the captions and the text of a catalog entry; one already being worked on answers
   * with the run it has */
  transcriptStart: (req: TranscribeRequest) => invoke<TranscriptJob>("transcript_start", { req }),
  /** answers a `conflict`: replace those files, or drop the new text */
  transcriptResolve: (runId: string, replace: boolean) =>
    invoke<void>("transcript_resolve", { runId, replace }),
  /** stops a run, or forgets one that failed */
  transcriptCancel: (runId: string) => invoke<void>("transcript_cancel", { runId }),
  /** the runs under way, waiting for an answer or failed */
  transcriptsList: () => invoke<TranscriptJob[]>("transcripts_list"),

  // separations
  /** what there is to choose from; the first time it asks the graphics card, which takes a moment */
  separationOptions: (itemId: number) =>
    invoke<SeparationOptions>("separation_options", { itemId }),
  /** asks for the voice and the music of a catalog entry; one already being worked on answers with
   * the run it has */
  separationStart: (req: SeparateRequest) => invoke<SeparationJob>("separation_start", { req }),
  /** answers a `conflict`: replace those files, or leave them and forget it */
  separationResolve: (runId: string, replace: boolean) =>
    invoke<void>("separation_resolve", { runId, replace }),
  /** stops a run, or forgets one that failed */
  separationCancel: (runId: string) => invoke<void>("separation_cancel", { runId }),
  /** the runs under way, waiting for an answer or failed */
  separationsList: () => invoke<SeparationJob[]>("separations_list"),

  // karaoke
  /** what is ready to be sung, the newest first */
  karaokeSongs: () => invoke<KaraokeSong[]>("karaoke_songs"),
  /** what lyrics there are for a catalog entry; it may ask the site, which takes some seconds */
  karaokeOptions: (itemId: number) => invoke<KaraokeOptions>("karaoke_options", { itemId }),
  /** Asks LRCLIB for the lyrics of a song. Only `words` go there. */
  karaokeFind: (itemId: number, words: string) =>
    invoke<KaraokeFound[]>("karaoke_find", { itemId, words }),
  /** gets a song ready; one already being worked on answers with the run it has */
  karaokePrepare: (request: KaraokePrepRequest) =>
    invoke<KaraokePrep>("karaoke_prepare", { request }),
  /** stops a run, or forgets one that failed */
  karaokeCancel: (runId: string) => invoke<void>("karaoke_cancel", { runId }),
  /** the runs under way or failed */
  karaokePreps: () => invoke<KaraokePrep[]>("karaoke_preps"),
  /** what a run could not go on without; canceled like any other install */
  karaokeInstall: (runId: string) => invoke<DepsReport>("karaoke_install", { runId }),
  karaokeLyrics: (itemId: number) => invoke<KaraokeLyrics>("karaoke_lyrics", { itemId }),
  /** saves them as reviewed, and times again the lines that changed */
  karaokeSaveLyrics: (itemId: number, lines: LyricLineEdit[]) =>
    invoke<KaraokeLyrics>("karaoke_save_lyrics", { itemId, lines }),
  /** puts others in their place, all of them */
  karaokePasteLyrics: (itemId: number, text: string) =>
    invoke<KaraokeLyrics>("karaoke_paste_lyrics", { itemId, text }),
  /** deletes what was prepared, never the song */
  karaokeRemove: (itemId: number) => invoke<void>("karaoke_remove", { itemId }),
  /** leaves it that many semitones lower or higher than the original, also while it is sung here */
  karaokeSetKey: (itemId: number, key: number) => invoke<void>("karaoke_set_key", { itemId, key }),
  /** the notes of a song, to be drawn */
  karaokeNotes: (itemId: number) => invoke<KaraokeNote[]>("karaoke_notes", { itemId }),
  /** what its music does, for the stage to move with it */
  karaokePulse: (itemId: number) => invoke<KaraokePulse>("karaoke_pulse", { itemId }),
  /** what microphones and speakers there are; it opens none */
  karaokeDevices: () => invoke<SoundDevices>("karaoke_devices"),
  /** Tries a microphone. It closes what was open: the song, or another one that was being tried. */
  karaokeCheck: (request: SoundCheckRequest) => invoke<SoundCheck>("karaoke_check", { request }),
  /** opens a song, in pause, and closes what was open */
  karaokeSing: (request: SingRequest) => invoke<SingState>("karaoke_sing", { request }),
  /** Whether the song gets it, or the microphone that is being tried: not when it is over, nor to
   * go on while nobody sees the window. */
  karaokeOrder: (runId: string, order: SingOrder) =>
    invoke<boolean>("karaoke_order", { runId, order }),
  /** The window takes the whole screen where it is, or gets back the size and the place it had.
   * `onFullScreen` tells when it is so. */
  fullScreen: (on: boolean) => invoke<void>("full_screen", { on }),
  /** the characters that were downloaded, and the one that is being tried */
  karaokeCharacters: () => invoke<KaraokeCharacter[]>("karaoke_characters"),
  /** the drawing of one of them: a PNG */
  karaokeCharacterSheet: (id: string) => invoke<ArrayBuffer>("karaoke_character_sheet", { id }),
  /** The characters that others drew. Only this and `karaokeCharacterGet` use the internet. */
  karaokeGallery: () => invoke<GalleryCharacter[]>("karaoke_gallery"),
  /** downloads one of the gallery, or its newer version */
  karaokeCharacterGet: (id: string) => invoke<KaraokeCharacter>("karaoke_character_get", { id }),
  karaokeCharacterRemove: (id: string) => invoke<void>("karaoke_character_remove", { id }),
  /** asks where to leave what is needed to draw one, and opens that folder; null if nobody chose */
  karaokeCharacterTemplate: () => invoke<string | null>("karaoke_character_template"),
  /** Asks for a folder and looks at what is in it; with `again`, at the same one. Null if nobody
   * chose. */
  karaokeCharacterTry: (again: boolean) =>
    invoke<CharacterTrial | null>("karaoke_character_try", { again }),
  /** opens the form of the gallery for the one that is being tried, and shows its drawing */
  karaokeCharacterSend: () => invoke<void>("karaoke_character_send"),
  /** opens the form to say that something is wrong with one */
  karaokeCharacterReport: (id: string) => invoke<void>("karaoke_character_report", { id }),

  // the stages: the same as with the characters
  /** a WebP */
  karaokeIncluded: (art: IncludedArt) => invoke<ArrayBuffer>("karaoke_included", { art }),
  karaokeVenues: () => invoke<KaraokeVenue[]>("karaoke_venues"),
  karaokeVenueSheet: (id: string) => invoke<ArrayBuffer>("karaoke_venue_sheet", { id }),
  /** a small one, for the gallery */
  karaokeVenueSmall: (id: string) => invoke<ArrayBuffer>("karaoke_venue_small", { id }),
  karaokeVenueGallery: () => invoke<GalleryVenue[]>("karaoke_venue_gallery"),
  karaokeVenueGet: (id: string) => invoke<KaraokeVenue>("karaoke_venue_get", { id }),
  karaokeVenueRemove: (id: string) => invoke<void>("karaoke_venue_remove", { id }),
  karaokeVenueTemplate: () => invoke<string | null>("karaoke_venue_template"),
  karaokeVenueTry: (again: boolean) => invoke<VenueTrial | null>("karaoke_venue_try", { again }),
  karaokeVenueSend: () => invoke<void>("karaoke_venue_send"),
  karaokeVenueReport: (id: string) => invoke<void>("karaoke_venue_report", { id }),

  // telegram
  /** whether there is a bot, and whose files it takes */
  telegramStatus: () => invoke<TelegramStatus>("telegram_status"),
  /** looks at the clipboard, once, for the key of a bot, and uses it; the key does not come here */
  telegramLookForKey: () => invoke<TelegramStatus>("telegram_look_for_key"),
  telegramSetKey: (key: string) => invoke<TelegramStatus>("telegram_set_key", { key }),
  /** uses the data of the person's own Telegram app, once Telegram accepts them */
  telegramSetApi: (apiId: string, apiHash: string) =>
    invoke<TelegramStatus>("telegram_set_api", { apiId, apiHash }),
  /** deletes them; the bot stays */
  telegramForgetApi: () => invoke<TelegramStatus>("telegram_forget_api"),
  /** waits for the start button of the bot to be pressed, at the address in `link` */
  telegramLink: () => invoke<TelegramStatus>("telegram_link"),
  /** stops waiting for it; the bot stays */
  telegramStopLinking: () => invoke<void>("telegram_stop_linking"),
  /** takes requests from the chat again, after it stopped */
  telegramListen: () => invoke<TelegramStatus>("telegram_listen"),
  /** deletes the key, and stops everything that uses it */
  telegramOff: () => invoke<TelegramStatus>("telegram_off"),
  /** sends a catalog entry to the linked account; one on its way answers with the run it has */
  telegramSend: (itemId: number) => invoke<TelegramSend>("telegram_send", { itemId }),
  /** stops a run, or forgets one that failed */
  telegramCancelSend: (runId: string) => invoke<void>("telegram_cancel_send", { runId }),
  /** the runs under way or failed */
  telegramSends: () => invoke<TelegramSend[]>("telegram_sends"),

  // rooms: their server
  /** it does not connect */
  roomServer: () => invoke<RoomServer>("room_server"),
  /** puts it in the account of the person, or brings it up to date. In `choice`, `account` is the
   * answer. `byHand`: with a permission that they copy. How it goes comes in `onRoomServer` */
  roomServerMake: (account: string | null = null, byHand = false) =>
    invoke<void>("room_server_make", { account, byHand }),
  /** the permission, for who does not copy it */
  roomServerPaste: (text: string) => invoke<void>("room_server_paste", { text }),
  roomServerRemove: (byHand = false) => invoke<void>("room_server_remove", { byHand }),
  /** stops it or, with nothing to stop, forgets what went wrong */
  roomServerCancel: () => invoke<void>("room_server_cancel"),
  /** the person deleted the permission that was left */
  roomServerForgetPermission: () => invoke<void>("room_server_forget_permission"),

  // rooms: how they go comes in `onRoomUpdate`
  /** the one there is, or the one that ended and nobody left yet */
  room: () => invoke<Room | null>("room"),
  /** opens one in the server of the person */
  roomOpen: (me: RoomMe) => invoke<Room>("room_open", { me }),
  /** the name of the server that an invitation goes to. It does not connect */
  roomRead: (invitation: string) => invoke<string>("room_read", { invitation }),
  /** calls at the door */
  roomJoin: (invitation: string, me: RoomMe) => invoke<Room>("room_join", { invitation, me }),
  /** if it is of the host, it is over for everybody */
  roomLeave: () => invoke<void>("room_leave"),
  /** hides the window as its X does, once the person said what to do with their room */
  hideWindow: () => invoke<void>("hide_window"),
  /** `RoomKnock.call`. Only the host, as all of these until `roomSkip` */
  roomAdmit: (call: number) => invoke<void>("room_admit", { call }),
  roomRefuse: (call: number) => invoke<void>("room_refuse", { call }),
  /** the invitation is another one from then on */
  roomPutOut: (id: number) => invoke<void>("room_put_out", { id }),
  /** another invitation, and nobody is put out: who calls with the one before is left out */
  renewRoom: () => invoke<void>("room_renew"),
  /** a song of Karaoke, or none */
  roomSong: (itemId: number | null) => invoke<void>("room_song", { itemId }),
  /** plans who sings, and in which order: nobody begins yet */
  roomTurns: (who: number[], difficulty: SingDifficulty) =>
    invoke<void>("room_turns", { who, difficulty }),
  /** begins with what was planned, or again with the same people once everybody sang */
  roomStart: () => invoke<void>("room_start"),
  roomStop: () => invoke<void>("room_stop"),
  /** `RoomTurn.turn`: one that is not over */
  roomSkip: (turn: number) => invoke<void>("room_skip", { turn }),
  /** gives up the own turn, before singing it or meanwhile */
  roomPass: () => invoke<void>("room_pass"),
  roomListen: (listens: boolean) => invoke<void>("room_listen", { listens }),
  /** another name or another character */
  roomMe: (me: RoomMe) => invoke<void>("room_me", { me }),
  /** downloads the song of the room and prepares it */
  roomGetSong: () => invoke<void>("room_get_song"),
  /** what the song is sung with, once it is here */
  roomSheet: () => invoke<RoomSheet>("room_sheet"),
  /** Opens the song for the own turn, in pause: from there it goes as one of `karaokeSing`. If it was
   * closed after a long pause, this opens it where it was, with its points: nobody gives the run. */
  roomSing: (request: RoomSingRequest) => invoke<SingState>("room_sing", { request }),
  /** whether the others only get the points of whoever sings here */
  roomMute: (muted: boolean) => invoke<void>("room_mute", { muted }),

  // settings
  settingsGet: () => invoke<Settings>("settings_get"),
  settingsSet: (settings: Settings) => invoke<Settings>("settings_set", { settings }),
  /** The link sent from the browser («Descargar con ymd»), handed over once. */
  takePendingUrl: () => invoke<string | null>("take_pending_url"),

  // auth
  browsersDetect: () => invoke<BrowserInfo[]>("browsers_detect"),
  cookiesInfo: () => invoke<CookieFileInfo | null>("cookies_info"),
  cookiesClear: () => invoke<void>("cookies_clear"),
  cookiesTest: (source: CookieSource) => invoke<CookieTestResult>("cookies_test", { source }),
  credentialsList: () => invoke<SiteCredential[]>("credentials_list"),
  credentialsSet: (extractor: string, username: string, password: string) =>
    invoke<SiteCredential[]>("credentials_set", { extractor, username, password }),
  credentialsDelete: (extractor: string) =>
    invoke<SiteCredential[]>("credentials_delete", { extractor }),

  // cookie bridge (ymd Cookies extension)
  extensionStatus: () => invoke<ExtensionStatus>("extension_status"),
  /** launches (or focuses) a browser; null = the default browser by its own executable;
   * `store` opens the extension's Chrome Web Store page in it */
  extensionOpenPage: (browser: Browser | null, store = false) =>
    invoke<void>("extension_open_page", { browser, store }),

  // diagnostics (local only: nothing is uploaded)
  /** «Exportar diagnóstico»: saved zip path, or null when the save dialog was cancelled */
  diagnosticsExport: () => invoke<string | null>("diagnostics_export"),

  // removing ymd
  /** what goes and what stays; nothing is touched */
  removalPreview: () => invoke<RemovalPreview>("removal_preview"),
  /** starts who removes everything, and closes ymd */
  removeEverything: () => invoke<void>("remove_everything"),
};
